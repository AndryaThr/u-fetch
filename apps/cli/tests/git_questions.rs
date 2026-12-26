//! Questions de git et de SSH (plan 85), contre un serveur SSH jetable.
//!
//! Chaque essai se relance lui-même dans un environnement à part : ni la configuration
//! git, ni les clés, ni l'agent, ni les serveurs connus de l'utilisateur ne servent.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use russh::keys::{Algorithm, PrivateKey};
use russh::server::{Auth, ChannelOpenHandle, Config, Handler, Msg, Session, VerifiedPublicKey};
use russh::{Channel, ChannelId};
use uf_core::git::{self, askpass};

const PASSPHRASE: &str = "correct horse battery";
const PASSWORD: &str = "sésame ouvre-toi";

// --- Serveur ---------------------------------------------------------------------

struct Connection {
    repository: PathBuf,
    allowed: Arc<Mutex<String>>,
    channel: Option<Channel<Msg>>,
}

impl Handler for Connection {
    type Error = russh::Error;

    async fn auth_publickey(
        &mut self,
        _: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        let sent = key.public_key.to_openssh().unwrap_or_default();
        let body = |text: &str| text.split_whitespace().nth(1).map(str::to_owned);
        Ok(if body(&sent) == body(&self.allowed.lock().unwrap()) {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn auth_password(&mut self, _: &str, password: &str) -> Result<Auth, Self::Error> {
        Ok(if password == PASSWORD {
            Auth::Accept
        } else {
            Auth::Reject {
                proceed_with_methods: Some(russh::MethodSet::from(
                    &[russh::MethodKind::Password][..],
                )),
                partial_success: false,
            }
        })
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channel = Some(channel);
        reply.accept().await;
        Ok(())
    }

    /// `git-upload-pack '/dépôt'` : le seul dépôt servi, quel que soit le chemin.
    async fn exec_request(
        &mut self,
        id: ChannelId,
        command: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let service = String::from_utf8_lossy(command);
        let service = service
            .split(' ')
            .next()
            .and_then(|name| name.strip_prefix("git-"))
            .filter(|name| ["upload-pack", "receive-pack"].contains(name));
        let (Some(service), Some(channel)) = (service, self.channel.take()) else {
            return Ok(());
        };
        session.channel_success(id)?;
        let mut child = tokio::process::Command::new("git")
            .arg(service)
            .arg(&self.repository)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let handle = session.handle();
        tokio::spawn(async move {
            let mut out = child.stdout.take().unwrap();
            let mut input = child.stdin.take().unwrap();
            let (mut reader, mut writer) = tokio::io::split(channel.into_stream());
            tokio::spawn(async move {
                let _ = tokio::io::copy(&mut reader, &mut input).await;
            });
            let _ = tokio::io::copy(&mut out, &mut writer).await;
            let code = child.wait().await.ok().and_then(|status| status.code());
            let _ = handle
                .exit_status_request(id, code.unwrap_or(1) as u32)
                .await;
            let _ = handle.close(id).await;
        });
        Ok(())
    }
}

struct Server {
    port: u16,
    runtime: Option<tokio::runtime::Runtime>,
}

impl Server {
    /// `port` 0 : libre. Chaque serveur a une clé neuve.
    fn start(port: u16, repository: &Path, allowed: &Arc<Mutex<String>>) -> Self {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let key = PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519);
        let mut config = Config::default();
        config.keys = vec![key.unwrap()];
        config.auth_rejection_time = Duration::ZERO;
        let config = Arc::new(config);
        let listener = runtime
            .block_on(tokio::net::TcpListener::bind(("127.0.0.1", port)))
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        let (repository, allowed) = (repository.to_owned(), allowed.clone());
        runtime.spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let connection = Connection {
                    repository: repository.clone(),
                    allowed: allowed.clone(),
                    channel: None,
                };
                let config = config.clone();
                tokio::spawn(async move {
                    if let Ok(running) = russh::server::run_stream(config, stream, connection).await
                    {
                        let _ = running.await;
                    }
                });
            }
        });
        Self {
            port,
            runtime: Some(runtime),
        }
    }

    fn url(&self) -> String {
        format!("ssh://ada@127.0.0.1:{}/shop.git", self.port)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.runtime.take().unwrap().shutdown_background();
    }
}

// --- Environnement ---------------------------------------------------------------

/// Relance l'essai `name` avec une configuration git et SSH à lui.
fn alone(name: &str) {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().to_string_lossy().replace('\\', "/");
    std::fs::write(
        home.path().join("ssh"),
        format!(
            "Host *\n  IdentityFile \"{path}/key\"\n  IdentitiesOnly yes\n  \
             UserKnownHostsFile \"{path}/known_hosts\"\n  GlobalKnownHostsFile none\n  \
             UpdateHostKeys no\n  NumberOfPasswordPrompts 2\n"
        ),
    )
    .unwrap();
    std::fs::write(
        home.path().join("gitconfig"),
        format!(
            "[user]\n  name = T\n  email = t@example.test\n[init]\n  defaultBranch = main\n\
             [core]\n  autocrlf = false\n  sshCommand = \"ssh -F '{path}/ssh'\"\n"
        ),
    )
    .unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--ignored", "--nocapture"])
        .env("HOME", home.path())
        .env("QUESTIONS_HOME", home.path())
        .env("GIT_CONFIG_GLOBAL", home.path().join("gitconfig"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("SSH_AUTH_SOCK", format!("{path}/agent.sock"))
        .env_remove("GIT_SSH")
        .env_remove("GIT_SSH_COMMAND")
        .env_remove("GIT_ASKPASS")
        .env_remove("SSH_ASKPASS")
        .status()
        .unwrap();
    assert!(status.success(), "{name} : {status}");
}

/// Programme que git trouverait, `ssh-keygen` ou `ssh-agent`, avec ses arguments.
fn beside_git(home: &Path, line: &str) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(home)
        .args(["-c", &format!("alias.uf-test=!{line}"), "uf-test"]);
    command
}

struct World {
    home: PathBuf,
    server: Server,
    allowed: Arc<Mutex<String>>,
}

fn world() -> World {
    let home = PathBuf::from(std::env::var_os("QUESTIONS_HOME").unwrap());
    askpass::set_helper(env!("CARGO_BIN_EXE_ufetch").into());
    let made = beside_git(&home, "ssh-keygen -q -t ed25519 -f key")
        .args(["-N", PASSPHRASE])
        .status()
        .unwrap();
    assert!(made.success());
    let allowed = Arc::new(Mutex::new(
        std::fs::read_to_string(home.join("key.pub")).unwrap(),
    ));
    let work = home.join("work");
    git::init(&work).unwrap();
    std::fs::write(work.join("a.txt"), "a").unwrap();
    git::commit_all(&work, "chore: first").unwrap();
    let bare = home.join("shop.git");
    git::clone(
        &work.to_string_lossy(),
        &home.join("seed"),
        |_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    let made = Command::new("git")
        .args(["clone", "--quiet", "--bare"])
        .args([&work, &bare])
        .status()
        .unwrap();
    assert!(made.success());
    let server = Server::start(0, &bare, &allowed);
    World {
        home,
        server,
        allowed,
    }
}

type Asked = Arc<Mutex<Vec<askpass::Question>>>;

/// Répond aux questions avec `reply`, et les garde.
fn asker(
    reply: impl Fn(&askpass::Question) -> Option<(&'static str, bool)> + Send + Sync + 'static,
) -> (askpass::Asker, Asked) {
    let asked = Asked::default();
    let log = asked.clone();
    let ask: askpass::Asker = Arc::new(move |question, _| {
        log.lock().unwrap().push(question.clone());
        reply(question).map(|(text, keep)| askpass::Answer {
            text: text.into(),
            keep,
        })
    });
    (ask, asked)
}

fn kinds(asked: &Asked) -> Vec<askpass::QuestionKind> {
    asked.lock().unwrap().iter().map(|q| q.kind).collect()
}

use askpass::QuestionKind::{HostKey, Passphrase, Password};

// --- Essais ----------------------------------------------------------------------

#[test]
fn a_key_with_a_passphrase() {
    alone("inner_passphrase");
}

#[test]
#[ignore = "lancé par a_key_with_a_passphrase"]
fn inner_passphrase() {
    let World {
        home,
        server,
        allowed,
    } = world();
    let url = server.url();
    let dir = home.join("clone");
    let clone = |ask| askpass::interactive(ask, || git::clone(&url, &dir, |_| {}, &never()));

    // Sans personne pour répondre : l'échec est rapide et nommé.
    let start = Instant::now();
    let error = git::clone(&url, &dir, |_| {}, &never()).unwrap_err();
    assert_eq!(error.code, "git-sign-in-needed", "{error:?}");
    assert!(start.elapsed() < Duration::from_secs(10));

    // Serveur inconnu, refusé : rien ne se clone, rien n'est retenu.
    let (ask, asked) = asker(|_| None);
    assert_eq!(clone(ask).unwrap_err().code, "git-cancelled");
    assert!(!dir.exists() && !home.join("known_hosts").exists());
    let question = asked.lock().unwrap()[0].clone();
    assert_eq!(question.kind, HostKey);
    assert_eq!(question.repository, url.replace("ada@", ""));
    assert!(question.subject.contains("127.0.0.1"), "{question:?}");
    let print = question.fingerprint.unwrap();
    assert!(print.starts_with("ED25519 SHA256:"), "{print}");

    // Serveur accepté, puis passphrase annulée : une seule fois demandée.
    let (ask, asked) = asker(|question| (question.kind == HostKey).then_some(("yes", false)));
    let start = Instant::now();
    assert_eq!(clone(ask).unwrap_err().code, "git-cancelled");
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!(kinds(&asked), [HostKey, Passphrase]);
    assert!(!dir.exists());

    // Mauvaise passphrase, puis la bonne. Le serveur est connu désormais.
    let (ask, asked) =
        asker(|question| Some((if question.again { PASSPHRASE } else { "wrong" }, false)));
    clone(ask).unwrap();
    assert!(dir.join("a.txt").exists());
    let asked = asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(asked.iter().all(|q| q.kind == Passphrase && !q.agent));
    assert!(asked[0].subject.ends_with("/key"), "{asked:?}");
    assert_eq!([asked[0].again, asked[1].again], [false, true]);

    // Le fetch automatique ne demande rien.
    let start = Instant::now();
    let error = git::fetch(&dir, None).unwrap_err();
    assert_eq!(error.code, "git-sign-in-needed");
    assert!(start.elapsed() < Duration::from_secs(10));

    // Push avec une question ; la réponse ne se trouve dans aucun message.
    std::fs::write(dir.join("b.txt"), "b").unwrap();
    git::commit_all(&dir, "chore: second").unwrap();
    let (ask, _) = asker(|_| Some((PASSPHRASE, false)));
    let said = askpass::interactive(ask, || git::push(&dir, None, false)).unwrap();
    assert!(!said.contains(PASSPHRASE));

    // Toujours fausse : une erreur claire, et un nouvel essai reste possible.
    let (ask, asked) = asker(|_| Some(("wrong", false)));
    let error = askpass::interactive(ask, || git::fetch(&dir, None)).unwrap_err();
    assert_eq!(error.code, "git-sign-in-needed");
    assert!(asked.lock().unwrap().len() > 1);
    assert!(!format!("{error:?}").contains("wrong"));
    let (ask, _) = asker(|_| Some((PASSPHRASE, false)));
    askpass::interactive(ask, || git::fetch(&dir, None)).unwrap();

    // Le serveur change de clé : refusé avant toute question.
    let port = server.port;
    drop(server);
    std::thread::sleep(Duration::from_millis(300));
    let _other = Server::start(port, &home.join("shop.git"), &allowed);
    let (ask, asked) = asker(|_| Some(("yes", false)));
    let error = askpass::interactive(ask, || git::fetch(&dir, None)).unwrap_err();
    assert_eq!(error.code, "git-host-changed", "{error:?}");
    assert_eq!(kinds(&asked), []);
}

#[test]
fn an_account_with_a_password() {
    alone("inner_password");
}

#[test]
#[ignore = "lancé par an_account_with_a_password"]
fn inner_password() {
    let World { home, server, .. } = world();
    std::fs::remove_file(home.join("key")).unwrap();
    std::fs::remove_file(home.join("key.pub")).unwrap();
    let (ask, asked) = asker(|question| match question.kind {
        HostKey => Some(("yes", false)),
        _ => Some((if question.again { PASSWORD } else { "faux" }, false)),
    });
    let dir = home.join("clone");
    askpass::interactive(ask, || {
        git::clone(&server.url(), &dir, |_| {}, &never()).unwrap();
    });
    assert_eq!(kinds(&asked), [HostKey, Password, Password]);
    assert!(asked.lock().unwrap()[1].subject.contains("ada@127.0.0.1"));
}

struct Agent(Child);

impl Drop for Agent {
    fn drop(&mut self) {
        #[cfg(windows)]
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &self.0.id().to_string()])
            .output();
        #[cfg(not(windows))]
        let _ = Command::new("pkill")
            .args(["-P", &self.0.id().to_string()])
            .output();
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_key_goes_to_the_agent_only_when_asked() {
    alone("inner_agent");
}

#[test]
#[ignore = "lancé par a_key_goes_to_the_agent_only_when_asked"]
fn inner_agent() {
    let World { home, server, .. } = world();
    // Un agent à nous, au premier plan, arrêté à la fin.
    let _agent = Agent(
        beside_git(&home, "ssh-agent -D -a \"$SSH_AUTH_SOCK\"")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let start = Instant::now();
    while !home.join("agent.sock").exists() && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let dir = home.join("clone");
    let (ask, asked) = asker(|question| match question.kind {
        HostKey => Some(("yes", false)),
        _ => Some((PASSPHRASE, false)),
    });
    askpass::interactive(ask, || {
        git::clone(&server.url(), &dir, |_| {}, &never()).unwrap();
    });
    assert!(asked.lock().unwrap()[1].agent);
    // Case non cochée : la question revient.
    let (ask, asked) = asker(|_| Some((PASSPHRASE, true)));
    askpass::interactive(ask, || git::fetch(&dir, None)).unwrap();
    assert_eq!(kinds(&asked), [Passphrase]);
    // Case cochée : plus aucune question, même pour le fetch automatique.
    git::fetch(&dir, None).unwrap();
}

fn never() -> AtomicBool {
    AtomicBool::new(false)
}

/// Un crochet git qui lance `ufetch` garde sa commande ; une question sans application
/// pour la recevoir est un échec, sans rien écrire.
#[test]
fn the_helper_is_only_for_questions() {
    let ufetch = |words: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ufetch"))
            .args(words)
            .env("U_FETCH_ASKPASS", "refuse")
            .output()
            .unwrap()
    };
    assert!(ufetch(&["--version"]).status.success());
    let refused = ufetch(&["Password for 'https://git.test': "]);
    assert!(!refused.status.success() && refused.stdout.is_empty());
}
