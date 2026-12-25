//! Jetons OAuth 2 dans un envoi complet (plan 28) : chaque flux par
//! l'application, renouvellement avant expiration et sur 401, révocation.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use uf_core::collections::Collections;
use uf_core::db::LocalDb;
use uf_core::exec::{ExecEvent, Header, HttpEngine, RequestBody};
use uf_core::history::{HistoryQuery, get as history_get, query as history_query};
use uf_core::oauth::{self, CallbackPage, Interaction, OAuthProgress, OAuthTokenInfo, Session};
use uf_core::oauth_tokens;
use uf_core::runner::{Pipeline, RunPlan, SendContext, plan_items};
use uf_core::script::ScriptPool;
use uf_core::secrets::{MemSecretStore, SecretStore};
use uf_core::settings::{SettingsFiles, SettingsStore};
use uf_core::tree::Tree;
use uf_core::{CoreError, Item};
use uf_store::storage::{FsStorage, Storage};
use uf_testkit::TestServer;

const PATH: &str = "collection/me.req.yaml";

struct Fixture {
    root: PathBuf,
    tree: Tree,
    settings: SettingsStore,
    secrets: Arc<MemSecretStore>,
    collections: Collections,
    collection_id: String,
    engine: Arc<HttpEngine>,
    pool: ScriptPool,
    base: String,
}

/// Une requête `/oauth/userinfo` qui hérite de l'auth du dossier racine.
fn fixture(server: &TestServer, name: &str, auth: &str) -> Fixture {
    let base = server.url().to_owned();
    let root = std::env::temp_dir().join(format!("uf-core-oauth-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let storage = FsStorage::new(&root);
    let write = |path: &str, text: String| storage.write(path, text.as_bytes()).unwrap();
    let auth: String = auth
        .lines()
        .map(|line| format!("  {}\n", line.trim()))
        .collect();
    write("ufetch.yaml", "format: 1\nid: C1\nname: Api\n".to_owned());
    write(
        "collection/_folder.yaml",
        format!(
            "format: 1\nid: ROOT\nvariables:\n  - name: baseUrl\n    value: {base}\nauth:\n  type: oauth2\n{auth}"
        ),
    );
    write(
        PATH,
        "format: 1\nid: R1\nname: Me\nmethod: GET\nurl: \"{{baseUrl}}/oauth/userinfo\"\nauth:\n  type: inherit\nexpect:\n  status:\n    - 200\n"
            .to_owned(),
    );
    let collections = Collections::in_memory().unwrap();
    let added = collections.add(&root).unwrap();
    let tree = Tree::open(&root);
    tree.reconcile().unwrap();
    Fixture {
        settings: SettingsStore::new(SettingsFiles {
            install: None,
            user: root.join("absent.yaml"),
        }),
        secrets: Arc::new(MemSecretStore::new()),
        collections,
        collection_id: added.collection.row.id.clone(),
        engine: Arc::new(HttpEngine::start()),
        pool: ScriptPool::new(Some(1)),
        tree,
        root,
        base,
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Fixture {
    fn pipeline(&self) -> Pipeline<'_> {
        let engine = self.engine.clone();
        Pipeline {
            tree: &self.tree,
            settings: &self.settings,
            collections: Some(&self.collections),
            pool: &self.pool,
            secrets: self.secrets.as_ref(),
            send: Arc::new(move |request| uf_core::send::wait(&engine, request)),
            realtime: None,
            collection_id: self.collection_id.clone(),
            overrides: Default::default(),
        }
    }

    fn session(&self) -> Session {
        let item: Item = self.tree.read_request(PATH).unwrap();
        self.pipeline().oauth_session(PATH, &item).unwrap().unwrap()
    }

    /// Obtention interactive ; `browser` joue le navigateur dans un autre thread.
    fn obtain(
        &self,
        browser: impl Fn(String, Arc<HttpEngine>) + Send + Sync + 'static,
    ) -> (Result<OAuthTokenInfo, CoreError>, Vec<OAuthProgress>) {
        let steps = Mutex::new(Vec::new());
        let browser = Arc::new(browser);
        let result = self.session().obtain(
            self.secrets.as_ref(),
            &Interaction {
                open: &|url| {
                    let (url, engine, browser) =
                        (url.to_owned(), self.engine.clone(), browser.clone());
                    std::thread::spawn(move || browser(url, engine));
                    Ok(())
                },
                progress: &|step| steps.lock().unwrap().push(step),
                cancel: &AtomicBool::new(false),
                page: CallbackPage {
                    done: "Connecté <b>".into(),
                    failed: "Refusé".into(),
                },
                redirect: None,
            },
        );
        (result, steps.into_inner().unwrap())
    }

    /// Lance la requête par le runner ; statut final reçu.
    fn send(&self) -> Result<u16, String> {
        let mut plan = RunPlan::new(plan_items(&self.tree, &[PATH.to_owned()]).unwrap());
        plan.iterations = 1;
        let report = uf_core::runner::run(
            &self.pipeline(),
            &plan,
            "RUN",
            Arc::new(AtomicBool::new(false)),
            Arc::default(),
            |_| {},
        );
        match report.results[0].error.clone() {
            Some(error) => Err(error.code),
            None => Ok(self.last_status()),
        }
    }

    fn db(&self) -> LocalDb {
        LocalDb::open(&self.root.join(".ufetch").join("local.db")).unwrap()
    }

    fn last_status(&self) -> u16 {
        let rows = history_query(
            &self.db(),
            &HistoryQuery {
                limit: 1,
                ..HistoryQuery::default()
            },
        )
        .unwrap();
        rows[0].status.unwrap() as u16
    }

    fn token(&self) -> String {
        let all =
            oauth_tokens::list(&self.db(), self.secrets.as_ref(), &self.collection_id).unwrap();
        assert_eq!(all.len(), 1);
        all[0].1.access_token.clone()
    }

    fn post(&self, path: &str, body: &str, kind: &str) -> u16 {
        let item = self.tree.read_request(PATH).unwrap();
        let effective = self.tree.effective(PATH, &item, &self.settings).unwrap();
        let mut request = effective.clone();
        request.auth = None;
        request.url = format!("{}{path}", self.base);
        let mut resolved = uf_core::request::resolve(&request, &self.root).unwrap();
        resolved.method = "POST".into();
        resolved.headers.push(Header::new("Content-Type", kind));
        resolved.body = RequestBody::Bytes(body.as_bytes().to_vec());
        uf_core::send::wait(&self.engine, resolved)
            .unwrap()
            .meta
            .status
    }

    /// Invalide le jeton d'accès côté serveur seulement.
    fn reject_on_server(&self, token: &str) {
        let body = format!("client_id=public-client&token={token}");
        assert_eq!(
            self.post("/oauth/revoke", &body, "application/x-www-form-urlencoded"),
            200
        );
    }
}

/// GET brut : statut, en-tête `Location` et corps. Un navigateur sans moteur.
fn get(url: &str, method: &str, body: &str) -> (String, Option<String>, String) {
    let url = url::Url::parse(url).unwrap();
    let address = (url.host_str().unwrap(), url.port().unwrap());
    let mut stream = std::net::TcpStream::connect(address).unwrap();
    let target = &url[url::Position::BeforePath..url::Position::AfterQuery];
    write!(
        stream,
        "{method} {target} HTTP/1.1\r\nHost: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        address.0,
        body.len()
    )
    .unwrap();
    let mut text = String::new();
    stream.read_to_string(&mut text).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    let location = head
        .lines()
        .filter_map(|line| line.split_once(": "))
        .find(|(name, _)| name.eq_ignore_ascii_case("location"))
        .map(|(_, value)| value.to_owned());
    let status = head.split_whitespace().nth(1).unwrap().to_owned();
    (status, location, body.to_owned())
}

const CODE: &str = "grant: authorization_code
    authUrl: \"{{baseUrl}}/oauth/authorize\"
    tokenUrl: \"{{baseUrl}}/oauth/token\"
    revocationUrl: \"{{baseUrl}}/oauth/revoke\"
    clientId: public-client
    pkce: true
    scope: read";

#[test]
fn the_authorization_code_flow_goes_through_the_browser_then_renews_and_revokes() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(&server, "code", CODE);
    // Aucun jeton : l'envoi le dit au lieu de partir sans authentification.
    assert_eq!(fixture.send(), Err("oauth-token-needed".to_owned()));

    let (info, steps) = fixture.obtain(|url, _| {
        let (_, location, _) = get(&url, "GET", "");
        let location = location.unwrap();
        // Visites parasites : icône, puis retour forgé avec un autre `state`.
        let icon = url::Url::parse(&location)
            .unwrap()
            .join("/favicon.ico")
            .unwrap();
        assert_eq!(get(icon.as_str(), "GET", "").0, "404");
        let forged = location.split("&state=").next().unwrap().to_owned() + "&state=faux";
        assert_eq!(get(&forged, "GET", "").0, "400");
        let (status, _, page) = get(&location, "GET", "");
        assert_eq!(status, "200");
        assert!(page.contains("Connecté &lt;b&gt;"), "{page}");
    });
    let info = info.unwrap();
    assert!(info.renewable);
    assert_eq!(info.path.as_deref(), Some("collection/_folder.yaml"));
    assert!(
        matches!(&steps[..], [OAuthProgress::Browser { url }] if url.contains("code_challenge="))
    );
    assert_eq!(fixture.send(), Ok(200));

    // 401 : renouvelé puis renvoyé une fois ; l'historique garde la bonne réponse.
    let first = fixture.token();
    fixture.reject_on_server(&first);
    assert_eq!(fixture.send(), Ok(200));
    let second = fixture.token();
    assert_ne!(first, second);

    // Expiration proche : renouvelé avant l'envoi.
    let mut tokens = oauth_tokens::load(
        &fixture.db(),
        fixture.secrets.as_ref(),
        &fixture.collection_id,
        &info.key,
    )
    .unwrap()
    .unwrap();
    tokens.expires_at = Some(1);
    oauth_tokens::save(
        &fixture.db(),
        fixture.secrets.as_ref(),
        &fixture.collection_id,
        &info.key,
        &tokens,
    )
    .unwrap();
    assert_eq!(fixture.send(), Ok(200));
    let third = fixture.token();
    assert_ne!(second, third);

    // Aucun jeton en clair, ni dans les fichiers, ni dans l'historique décodé.
    let rows = history_query(
        &fixture.db(),
        &HistoryQuery {
            limit: 50,
            ..HistoryQuery::default()
        },
    )
    .unwrap();
    assert!(rows.len() >= 3);
    for row in &rows {
        let detail = history_get(&fixture.db(), row.id).unwrap().unwrap();
        let text = serde_json::to_string(&detail).unwrap();
        for token in [&first, &second, &third] {
            assert!(!text.contains(token.as_str()), "{text}");
        }
    }
    for entry in std::fs::read_dir(fixture.root.join(".ufetch")).unwrap() {
        let raw = std::fs::read(entry.unwrap().path()).unwrap();
        for token in [&first, &second, &third] {
            assert!(!raw.windows(token.len()).any(|w| w == token.as_bytes()));
        }
    }

    let listed = oauth::list(
        &fixture.tree,
        fixture.secrets.as_ref(),
        &fixture.collection_id,
    )
    .unwrap();
    assert_eq!(listed.len(), 1);
    // Comme le gestionnaire de jetons : à partir de la clé, sans la requête.
    let key = fixture.session().key().to_owned();
    let listed = oauth::list(
        &fixture.tree,
        fixture.secrets.as_ref(),
        &fixture.collection_id,
    )
    .unwrap();
    assert_eq!(listed[0].path.as_deref(), Some("collection/_folder.yaml"));
    let pipeline = fixture.pipeline();
    assert!(pipeline.oauth_session_of("ROOT/autre").unwrap().is_none());
    let session = pipeline.oauth_session_of(&key).unwrap().unwrap();
    session.revoke(fixture.secrets.as_ref()).unwrap();
    assert!(
        fixture
            .session()
            .status(fixture.secrets.as_ref())
            .unwrap()
            .is_none()
    );
    assert_eq!(
        get(&format!("{}/oauth/userinfo", fixture.base), "GET", "").0,
        "401"
    );
}

#[test]
fn a_refused_renewal_keeps_the_original_answer() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(&server, "refused", CODE);
    fixture
        .obtain(|url, _| {
            get(&get(&url, "GET", "").1.unwrap(), "GET", "");
        })
        .0
        .unwrap();
    let key = fixture
        .session()
        .status(fixture.secrets.as_ref())
        .unwrap()
        .unwrap()
        .key;
    let tokens = oauth_tokens::load(
        &fixture.db(),
        fixture.secrets.as_ref(),
        &fixture.collection_id,
        &key,
    )
    .unwrap()
    .unwrap();
    fixture.reject_on_server(&tokens.access_token);
    fixture.reject_on_server(tokens.refresh_token.as_deref().unwrap());
    assert_eq!(fixture.send(), Ok(401));
    // À l'écran aussi : le 401 retenu est rendu entier, une seule fois.
    let (events, finished) = stream(&fixture, || {});
    assert_eq!(statuses(&events), [401]);
    assert!(matches!(events.last(), Some(ExecEvent::Done { .. })));
    assert_eq!(finished.unwrap().0, 401);
}

#[test]
fn unattended_flows_get_their_token_while_sending() {
    let server = TestServer::start().unwrap();
    for (name, auth) in [
        (
            "client",
            "grant: client_credentials
            tokenUrl: \"{{baseUrl}}/oauth/token\"
            clientId: demo-client
            clientSecret: demo-secret
            clientAuth: header",
        ),
        (
            "password",
            "grant: password
            tokenUrl: \"{{baseUrl}}/oauth/token\"
            clientId: demo-client
            clientSecret: demo-secret
            username: ada
            password: lovelace",
        ),
    ] {
        let fixture = fixture(&server, name, auth);
        assert_eq!(fixture.send(), Ok(200), "{name}");
        let token = fixture.token();
        fixture.reject_on_server(&token);
        assert_eq!(fixture.send(), Ok(200), "{name} après 401");
        assert_ne!(token, fixture.token());
    }
}

#[test]
fn the_implicit_flow_relays_the_fragment() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(
        &server,
        "implicit",
        "grant: implicit
        authUrl: \"{{baseUrl}}/oauth/authorize\"
        clientId: public-client",
    );
    let (info, _) = fixture.obtain(|url, _| {
        let location = get(&url, "GET", "").1.unwrap();
        let (page, fragment) = location.split_once('#').unwrap();
        // Le serveur local ne voit pas le fragment : sa page le lui renvoie.
        assert!(get(page, "GET", "").2.contains("location.hash"));
        assert_eq!(get(page, "POST", fragment).0, "200");
    });
    assert!(!info.unwrap().renewable);
    assert_eq!(fixture.send(), Ok(200));
}

#[test]
fn the_device_flow_waits_for_the_user_and_can_be_cancelled() {
    let server = TestServer::start().unwrap();
    let auth = "grant: device_code
        tokenUrl: \"{{baseUrl}}/oauth/token\"
        deviceUrl: \"{{baseUrl}}/oauth/device/code\"
        clientId: public-client
        scope: pending read";
    let fixture = fixture(&server, "device", auth);
    let (info, steps) = fixture.obtain(|_, _| {});
    assert!(info.unwrap().renewable);
    assert!(
        matches!(&steps[..], [OAuthProgress::Device { user_code, .. }] if user_code.len() == 9)
    );
    assert_eq!(fixture.send(), Ok(200));

    let cancel = AtomicBool::new(false);
    let error = fixture
        .session()
        .obtain(
            fixture.secrets.as_ref(),
            &Interaction {
                open: &|_| {
                    cancel.store(true, Ordering::Relaxed);
                    Ok(())
                },
                progress: &|_| {},
                cancel: &cancel,
                page: CallbackPage::default(),
                redirect: None,
            },
        )
        .unwrap_err();
    assert_eq!(error.code, "oauth-cancelled");
}

#[test]
fn generated_code_shows_where_the_token_goes() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(&server, "codegen", CODE);
    let item = fixture.tree.read_request(PATH).unwrap();
    let effective = fixture
        .tree
        .effective(PATH, &item, &fixture.settings)
        .unwrap();
    let request =
        uf_core::request::resolve(&oauth::with_placeholder(effective), &fixture.root).unwrap();
    assert!(
        request
            .headers
            .iter()
            .any(|header| header.value == "Bearer <access_token>")
    );
}

#[test]
fn a_draft_without_oauth_has_no_session() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(&server, "none", CODE);
    let mut json = uf_core::request::item_to_json(&fixture.tree.read_request(PATH).unwrap());
    json["auth"] = serde_json::json!({ "type": "none" });
    let item = uf_core::request::item_from_json(PATH, &json).unwrap();
    assert!(
        fixture
            .pipeline()
            .oauth_session(PATH, &item)
            .unwrap()
            .is_none()
    );
    let context = SendContext::default();
    let prepared = fixture
        .pipeline()
        .prepare(PATH, &item, &context, &mut |_| {})
        .unwrap();
    assert!(prepared.oauth.is_none());
}

const UNATTENDED: &str = "grant: client_credentials
    tokenUrl: \"{{baseUrl}}/oauth/token\"
    clientId: demo-client
    clientSecret: demo-secret";

/// Statuts montrés à l'UI, un par réponse.
fn statuses(events: &[ExecEvent]) -> Vec<u16> {
    let status = |event: &ExecEvent| match event {
        ExecEvent::Headers { status, .. } => Some(*status),
        _ => None,
    };
    events.iter().filter_map(status).collect()
}

/// Envoi en flux, comme l'écran d'une requête : événements visibles, et statut
/// et jeton rendus à la fin. `before` agit entre la préparation et le départ.
fn stream(fixture: &Fixture, before: impl FnOnce()) -> (Vec<ExecEvent>, Option<(u16, String)>) {
    let item = fixture.tree.read_request(PATH).unwrap();
    let prepared = fixture
        .pipeline()
        .prepare(PATH, &item, &SendContext::default(), &mut |_| {})
        .unwrap();
    before();
    let streams = uf_core::send::Streams::new(fixture.engine.clone(), fixture.secrets.clone());
    let (events_tx, events) = std::sync::mpsc::channel();
    let (finished_tx, finished) = std::sync::mpsc::channel();
    streams.send(
        prepared.resolved,
        prepared.oauth,
        move |event| events_tx.send(event).unwrap(),
        move |sent| {
            let sent_token = sent
                .request
                .headers
                .iter()
                .find(|header| header.name == "Authorization")
                .map(|header| header.value.clone())
                .unwrap();
            assert_eq!(
                sent.renewed_token.map(|token| format!("Bearer {token}")),
                (sent.meta.status == 200).then(|| sent_token.clone())
            );
            finished_tx.send((sent.meta.status, sent_token)).unwrap();
        },
    );
    (events.iter().collect(), finished.recv().ok())
}

#[test]
fn a_streamed_send_hides_the_401_that_a_renewal_repairs() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(&server, "stream", UNATTENDED);
    assert_eq!(fixture.send(), Ok(200));
    let token = fixture.token();

    let (events, finished) = stream(&fixture, || fixture.reject_on_server(&token));
    assert_eq!(statuses(&events), [200]);
    let done = events
        .iter()
        .filter(|event| matches!(event, ExecEvent::Done { .. }))
        .count();
    assert_eq!(done, 1);
    let (status, sent) = finished.unwrap();
    assert_eq!(status, 200);
    assert_ne!(sent, format!("Bearer {token}"));
    assert_eq!(sent, format!("Bearer {}", fixture.token()));
}

/// Trousseau qui annule l'envoi à la première lecture : le renouvellement vient
/// de commencer, aucun transfert n'est en cours.
#[derive(Debug, Default)]
struct CancelOnRead {
    inner: Arc<MemSecretStore>,
    sent: OnceLock<(uf_core::send::Streams, u32)>,
}

impl SecretStore for CancelOnRead {
    fn get(&self, key: &str) -> Option<String> {
        let (streams, id) = self.sent.wait();
        streams.cancel(*id);
        self.inner.get(key)
    }
    fn set(&self, key: &str, value: &str) -> Result<(), CoreError> {
        self.inner.set(key, value)
    }
    fn delete(&self, key: &str) -> Result<(), CoreError> {
        self.inner.delete(key)
    }
}

#[test]
fn cancelling_during_the_renewal_gives_up_the_second_send() {
    let server = TestServer::start().unwrap();
    let fixture = fixture(&server, "stream-cancel", UNATTENDED);
    assert_eq!(fixture.send(), Ok(200));
    let item = fixture.tree.read_request(PATH).unwrap();
    let prepared = fixture
        .pipeline()
        .prepare(PATH, &item, &SendContext::default(), &mut |_| {})
        .unwrap();
    fixture.reject_on_server(&fixture.token());
    let secrets = Arc::new(CancelOnRead {
        inner: fixture.secrets.clone(),
        sent: OnceLock::new(),
    });
    let streams = uf_core::send::Streams::new(fixture.engine.clone(), secrets.clone());
    let (tx, events) = std::sync::mpsc::channel();
    let id = streams.send(
        prepared.resolved,
        prepared.oauth,
        move |event| tx.send(event).unwrap(),
        |_| panic!("envoi annulé"),
    );
    secrets.sent.set((streams, id)).unwrap();
    let events: Vec<ExecEvent> = events.iter().collect();
    assert_eq!(statuses(&events), [0u16; 0]);
    assert!(matches!(events.last(), Some(ExecEvent::Cancelled)));
}
