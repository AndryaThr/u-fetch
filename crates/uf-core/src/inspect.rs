//! Ce qui entoure un élément ouvert (plan 79) : authentification et en-têtes hérités,
//! remarques avant l'envoi, et fichiers qui le citent.

use std::path::Path;

use rayon::prelude::*;
use serde::Serialize;
use uf_git::scan::{self, ScanFile};
use uf_model::CoreError;
use uf_model::auth::AuthConfig;
use uf_model::node::Node;
use uf_model::record::ToNode;
use uf_store::file::{self, Item, ItemFile, Kind};
use uf_store::index::{EntryKind, IndexEntry};
use uf_store::storage::Storage;
use uf_store::yaml;

use crate::lint::{self, Diagnostic};
use crate::request;
use crate::settings::SettingsStore;
use crate::tree::Tree;
use crate::variables::LoadedVariables;

/// Dossier (ou réglages) d'où vient une valeur héritée.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Origin {
    /// `None` : réglages (`requestDefaults.defaultHeaders`).
    pub path: Option<String>,
    /// Nom du dossier ; `None` pour la racine de la collection et les réglages.
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct InheritedHeader {
    pub name: String,
    pub value: String,
    pub origin: Origin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct InheritedAuth {
    /// Code du type (`bearer`, `oauth2`…).
    pub kind: String,
    /// `None` : définie par l'élément lui-même.
    pub origin: Option<Origin>,
}

/// Informations de la section « Infos » pour une requête.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ItemContext {
    /// Adresse avec ses paramètres et ses variables remplacées, secrets masqués.
    pub address: String,
    pub auth: InheritedAuth,
    /// En-têtes ajoutés par les réglages et les dossiers, sans ceux que la requête redéfinit.
    pub headers: Vec<InheritedHeader>,
    /// À corriger avant d'envoyer ; textes `lint-<code>`.
    pub remarks: Vec<Diagnostic>,
}

fn origin(path: &str, folder: &uf_model::collection::Folder) -> Origin {
    Origin {
        path: Some(path.to_owned()),
        name: folder.name.clone(),
    }
}

/// Contexte du brouillon `item` de `path`.
pub fn context(
    storage: &dyn Storage,
    root: &Path,
    path: &str,
    item: &Item,
    settings: &SettingsStore,
    variables: &LoadedVariables,
    allowed_secrets: &[String],
) -> Result<ItemContext, CoreError> {
    let effective = request::effective(storage, root, path, item, settings)?;
    let chain = request::folder_chain(storage, path)?;
    let config = effective.auth.clone().unwrap_or(AuthConfig::None);
    let auth_origin = effective
        .auth_source
        .as_ref()
        .filter(|source| source.path != path)
        .and_then(|source| chain.iter().find(|(file, _)| *file == source.path))
        .map(|(file, folder)| origin(file, folder));

    // Du plus lointain au plus proche : un nom repris remplace celui d'avant.
    let own = own_header_names(item);
    let mut headers: Vec<InheritedHeader> = Vec::new();
    let defaults = Origin {
        path: None,
        name: None,
    };
    let layers = std::iter::once((defaults, effective.settings.default_headers.as_slice())).chain(
        chain
            .iter()
            .map(|(file, folder)| (origin(file, folder), folder.headers.as_slice())),
    );
    for (origin, layer) in layers {
        for header in layer.iter().filter(|header| header.enabled) {
            headers.retain(|known| !known.name.eq_ignore_ascii_case(&header.name));
            headers.push(InheritedHeader {
                name: header.name.clone(),
                value: header.value.clone().unwrap_or_default(),
                origin: origin.clone(),
            });
        }
    }
    headers.retain(|header| {
        !own.iter()
            .any(|name| name.eq_ignore_ascii_case(&header.name))
    });

    let mut remarks = lint::draft(&effective, item, path, variables)?;
    // Un paramètre de chemin est déjà posé dans l'adresse : une seule remarque, à sa place.
    let in_path: Vec<Option<String>> = remarks
        .iter()
        .filter(|remark| {
            remark
                .args
                .get("field")
                .is_some_and(|f| f.starts_with("pathParams"))
        })
        .map(|remark| remark.args.get("name").cloned())
        .collect();
    remarks.retain(|remark| {
        remark.args.get("field").is_none_or(|field| field != "url")
            || remark.code != "var-undefined"
            || !in_path.contains(&remark.args.get("name").cloned())
    });
    let id = item.head().map(|head| head.id).unwrap_or_default();
    let mut remark = |code: &str, args: Vec<(&str, String)>| {
        remarks.push(Diagnostic::whole(id, path, code, args));
    };
    if auth_origin.is_none()
        && let Some(field) = missing_auth_field(&config)
    {
        remark(
            "auth-incomplete",
            vec![("field", "auth".into()), ("name", field.into())],
        );
    }
    if let Some(code) = address_problem(&effective.url, item, variables) {
        remark(code, vec![("field", "url".into())]);
    }
    for (field, rule) in clear_secrets(path, item, allowed_secrets)? {
        remark("secret-suspected", vec![("field", field), ("name", rule)]);
    }
    Ok(ItemContext {
        address: address(&effective, variables),
        auth: InheritedAuth {
            kind: config.kind_code().to_owned(),
            origin: auth_origin,
        },
        headers,
        remarks,
    })
}

/// Adresse qui partirait ; une variable non définie y reste écrite `{{nom}}`.
fn address(request: &request::EffectiveRequest, variables: &LoadedVariables) -> String {
    let render = |text: &str| {
        variables
            .resolver
            .render(text)
            .map_or_else(|_| text.to_owned(), |rendered| rendered.text)
    };
    let rendered = |list: &[uf_model::collection::KeyValue]| {
        let mut list = list.to_vec();
        for param in &mut list {
            param.name = render(&param.name);
            param.value = param.value.as_deref().map(render);
        }
        list
    };
    let url = request::apply_path_params(&render(&request.url), &rendered(&request.path_params));
    let secrets: Vec<String> = crate::variables::secret_entries(variables)
        .into_iter()
        .map(|(_, value)| value)
        .collect();
    uf_vars::mask(
        &request::apply_query_params(&url, &rendered(&request.params)),
        &secrets,
    )
}

fn own_header_names(item: &Item) -> Vec<String> {
    let Node::Map(map) = item.to_node() else {
        return Vec::new();
    };
    let Some(Node::Seq(rows)) = map.get("headers") else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| match row {
            Node::Map(row) if !is_text(row.get("enabled"), "false") => match row.get("name") {
                Some(Node::Scalar(name)) => Some(name.text.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn is_text(node: Option<&Node>, text: &str) -> bool {
    matches!(node, Some(Node::Scalar(scalar)) if scalar.text == text)
}

/// Premier champ vide sans lequel cette authentification ne peut pas marcher.
fn missing_auth_field(config: &AuthConfig) -> Option<&'static str> {
    let required: &[&str] = match config.kind_code() {
        "bearer" => &["token"],
        "basic" | "digest" | "ntlm" => &["username"],
        "apikey" => &["key", "value"],
        "oauth2" => &["clientId"],
        "oauth1" => &["consumerKey"],
        "awsv4" => &["accessKey", "secretKey"],
        "edgegrid" => &["clientToken"],
        "asap" => &["privateKey"],
        _ => &[],
    };
    let Node::Map(map) = config.to_node() else {
        return None;
    };
    required.iter().copied().find(|field| match map.get(field) {
        Some(Node::Scalar(value)) => value.text.trim().is_empty(),
        Some(_) => false,
        None => true,
    })
}

/// Adresse vide, ou qui n'en est pas une une fois les variables remplacées.
fn address_problem(url: &str, item: &Item, variables: &LoadedVariables) -> Option<&'static str> {
    // Un serveur LLM ou MCP a une adresse par défaut, ou une commande.
    if matches!(item, Item::Llm(_) | Item::Mcp(_)) {
        return None;
    }
    if url.trim().is_empty() {
        return Some("url-empty");
    }
    let text = variables.resolver.render(url).ok()?.text;
    // Variable non définie : déjà signalée pour elle-même.
    if text.contains("{{") {
        return None;
    }
    let text = text.trim();
    let absolute = if text.contains("://") {
        text.to_owned()
    } else {
        format!("http://{text}")
    };
    let valid = url::Url::parse(&absolute).is_ok_and(|url| url.has_host());
    (!valid).then_some("url-invalid")
}

/// Secrets probables écrits dans le brouillon : champ et règle de détection.
fn clear_secrets(
    path: &str,
    item: &Item,
    allowed: &[String],
) -> Result<Vec<(String, String)>, CoreError> {
    let text = file::write(&ItemFile {
        header: String::new(),
        item: item.clone(),
        read_only: None,
    })?;
    let keys = yaml::key_lines(&text);
    let mut out: Vec<(String, String)> =
        scan::scan_allowed(&[ScanFile::new(path.to_owned(), text)], allowed)
            .into_iter()
            .map(|finding| {
                let field = keys
                    .iter()
                    .take_while(|(_, line)| *line <= finding.line as usize)
                    .last()
                    .map(|(key, _)| key.clone())
                    .unwrap_or_default();
                (field, finding.rule)
            })
            .collect();
    out.dedup();
    Ok(out)
}

/// Fichiers qui citent l'élément `path` : automatisations, tests de charge, scripts,
/// descriptions. Un fichier est retenu s'il contient son identifiant, son chemin, ou son
/// nom dans un `setNextRequest`.
pub fn used_by(tree: &Tree, path: &str) -> Result<Vec<Usage>, CoreError> {
    let snapshot = tree.snapshot();
    let entries = &snapshot.entries;
    let target = entries
        .iter()
        .find(|entry| entry.path == path)
        .ok_or_else(|| CoreError::new("item-unknown").arg("path", path))?;
    let needles = needles(target);
    let storage = tree.storage();
    let files: Vec<String> = storage
        .list("")
        .map_err(|e| {
            CoreError::new("io")
                .arg("path", "")
                .arg("message", e.to_string())
        })?
        .into_iter()
        .filter(|file| file != path)
        .filter(|file| {
            Kind::of(file).is_some_and(|kind| {
                kind.is_request() || matches!(kind, Kind::Automation | Kind::Load | Kind::Folder)
            })
        })
        .collect();
    let mut out: Vec<Usage> = files
        .into_par_iter()
        .filter_map(|file| {
            let text = String::from_utf8(storage.read(&file).ok()?).ok()?;
            if !needles.iter().any(|needle| text.contains(needle.as_str())) {
                return None;
            }
            let entry = entries.iter().find(|entry| entry.path == file);
            Some(Usage {
                id: entry.map(|entry| entry.id.clone()),
                kind: entry.map(|entry| entry.kind),
                name: entry.map(|entry| entry.name.clone()).or_else(|| {
                    let item = file::read(Kind::of(&file)?, &text).ok()?.item;
                    item.head().map(|head| head.name.to_owned())
                }),
                path: file,
            })
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

fn needles(target: &IndexEntry) -> Vec<String> {
    let mut out = vec![target.id.clone(), target.path.clone()];
    if target.kind != EntryKind::Folder && target.kind != EntryKind::Automation {
        for quote in ['"', '\'', '`'] {
            out.push(format!("setNextRequest({quote}{}{quote})", target.name));
        }
    }
    out.retain(|needle| !needle.is_empty());
    out
}

/// Fichier qui cite un élément.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Usage {
    /// Absents pour un fichier hors de l'arbre (test de charge, dossier racine).
    pub id: Option<String>,
    pub kind: Option<EntryKind>,
    pub name: Option<String>,
    pub path: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemSecretStore;

    #[test]
    fn a_request_knows_what_surrounds_it() {
        let dir = std::env::temp_dir().join(format!("uf-inspect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (path, text) in [
            ("ufetch.yaml", "format: 1\nid: C\nname: C\n"),
            (
                "collection/_folder.yaml",
                "format: 1\nid: ROOT\nheaders:\n  - name: X-Team\n    value: core\n  - name: Accept\n    value: a\nvariables:\n  - name: host\n    value: https://api.test\n",
            ),
            (
                "collection/users/_folder.yaml",
                "format: 1\nid: USERS\nname: Users\nauth:\n  type: basic\n  username: ana\n  password: x\n",
            ),
            (
                "collection/users/get.req.yaml",
                "format: 1\nid: GETUSER\nname: Get user\nmethod: GET\nurl: \"{{host}}/users\"\n",
            ),
            (
                "collection/next.req.yaml",
                "format: 1\nid: NEXT\nname: Next\nmethod: GET\nurl: https://a.test\nscripts:\n  postResponse: |-\n    pm.execution.setNextRequest('Get user');\n",
            ),
            (
                "automations/nightly.auto.yaml",
                "format: 1\nid: AUTO\nname: Nightly\nsteps:\n  - id: a\n    request: GETUSER\n",
            ),
            (
                "loads/peak.load.yaml",
                "format: 1\nid: LOAD\nname: Peak\nscenario: collection/users/get.req.yaml\n",
            ),
        ] {
            let file = dir.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let tree = Tree::open(&dir);
        tree.reconcile().unwrap();
        let settings = SettingsStore::new(crate::settings::SettingsFiles {
            install: None,
            user: dir.join("absent.yaml"),
        });
        let path = "collection/users/get.req.yaml";
        let look = |text: &str| {
            let item = file::read(Kind::Request, text).unwrap().item;
            let variables = crate::variables::load_variables(
                tree.storage(),
                path,
                &[],
                &MemSecretStore::default(),
                "C",
                Vec::new(),
            )
            .unwrap();
            context(
                tree.storage(),
                &dir,
                path,
                &item,
                &settings,
                &variables,
                &[],
            )
            .unwrap()
        };
        let codes = |context: &ItemContext| -> Vec<(String, String)> {
            let field = |d: &Diagnostic| d.args.get("field").cloned().unwrap_or_default();
            let mut out: Vec<_> = context
                .remarks
                .iter()
                .map(|d| (d.code.clone(), field(d)))
                .collect();
            out.sort();
            out
        };

        let saved = look(&std::fs::read_to_string(dir.join(path)).unwrap());
        assert_eq!(saved.auth.kind, "basic");
        assert_eq!(
            saved.auth.origin.as_ref().unwrap().name.as_deref(),
            Some("Users")
        );
        let team = saved.headers.iter().find(|h| h.name == "X-Team").unwrap();
        assert_eq!(team.origin.path.as_deref(), Some("collection/_folder.yaml"));
        assert_eq!(codes(&saved), []);
        assert_eq!(saved.address, "https://api.test/users");

        let draft = look(
            "format: 1\nid: GETUSER\nname: Get user\nmethod: GET\nurl: \"https://\"\nheaders:\n  - name: accept\n    value: b\n  - name: X-Key\n    value: \"{{absent}} AKIAIOSFODNN7REALKEY\"\nauth:\n  type: bearer\n  token: \"\"\n",
        );
        assert_eq!(draft.auth.origin, None);
        assert!(
            !draft.headers.iter().any(|h| h.name == "Accept"),
            "redéfini"
        );
        let codes = codes(&draft);
        for expected in [
            ("auth-incomplete", "auth"),
            ("secret-suspected", "headers"),
            ("url-invalid", "url"),
        ] {
            assert!(
                codes.contains(&(expected.0.into(), expected.1.into())),
                "{expected:?} : {codes:?}"
            );
        }
        assert!(codes.iter().any(|(code, _)| code == "var-undefined"));

        let used: Vec<String> = used_by(&tree, path)
            .unwrap()
            .into_iter()
            .map(|usage| usage.name.unwrap())
            .collect();
        assert_eq!(used, ["Nightly", "Next", "Peak"]);
        tree.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
