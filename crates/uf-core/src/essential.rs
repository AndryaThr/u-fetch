//! Version web réduite (plan 83) : ce qu'elle offre, et ce qui reste au bureau. Les
//! fichiers ne changent pas : un élément avancé est montré, pas modifié.

use std::path::Path;

use serde::Serialize;
use uf_model::CoreError;
use uf_store::file::Item;
use uf_store::storage::Storage;

use crate::request;
use crate::scripts;
use crate::settings::SettingsStore;

/// Ce cœur est celui de la page web. Constante : ce qu'elle écarte n'est même pas
/// compilé dans le fichier que la page télécharge.
pub const ESSENTIAL: bool = cfg!(target_os = "wasi");

/// Authentifications de la version web.
const AUTHS: [&str; 5] = ["none", "basic", "bearer", "apikey", "oauth2"];

/// Ce qu'une requête, dossiers compris, demande et que seul le bureau sait faire.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DesktopOnly {
    /// Elle part sans exécuter ses scripts.
    pub scripts: bool,
    /// Elle ne part pas : ce type d'authentification manque.
    pub auth: Option<String>,
}

pub fn desktop_only(
    storage: &dyn Storage,
    root: &Path,
    path: &str,
    item: &Item,
    settings: &SettingsStore,
) -> Result<DesktopOnly, CoreError> {
    let auth = request::effective_auth(storage, root, path, item, settings)?.kind;
    Ok(DesktopOnly {
        scripts: !scripts::collect(storage, path, item)?.is_empty(),
        auth: (!AUTHS.contains(&auth.as_str())).then_some(auth),
    })
}

/// Refuse d'envoyer ce qui partirait autrement que sur le bureau.
pub fn check(
    storage: &dyn Storage,
    root: &Path,
    path: &str,
    item: &Item,
    settings: &SettingsStore,
) -> Result<(), CoreError> {
    if !matches!(item, Item::Request(_)) {
        return Err(CoreError::new("desktop-only"));
    }
    match desktop_only(storage, root, path, item, settings)?.auth {
        Some(kind) => Err(CoreError::new("desktop-only-auth").arg("type", kind)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uf_store::collection::read_file;
    use uf_store::storage::MemStorage;

    /// Collection dont le dossier `signed` a une authentification et un test.
    fn verdict(path: &str, text: &str) -> (Result<(), CoreError>, DesktopOnly) {
        let s = MemStorage::default();
        for (name, content) in [
            ("collection/_folder.yaml", "format: 1\nid: R\n"),
            (
                "collection/signed/_folder.yaml",
                "format: 1\nid: S\nauth: { type: digest, username: ada, password: p }\nscripts: { postResponse: 'pm.test(1)' }\n",
            ),
            (path, text),
        ] {
            s.write(name, content.as_bytes()).unwrap();
        }
        let settings = SettingsStore::new(crate::settings::SettingsFiles {
            install: None,
            user: std::env::temp_dir().join("uf-core-essential-absent.yaml"),
        });
        let root = Path::new("absent-root");
        let item = read_file(&s, path).unwrap().item;
        (
            check(&s, root, path, &item, &settings),
            desktop_only(&s, root, path, &item, &settings).unwrap_or_default(),
        )
    }

    const REQUEST: &str = "format: 1\nid: Q\nname: Q\nmethod: GET\nurl: http://h/\n";

    #[test]
    fn plain_request_is_sent() {
        let (sent, limits) = verdict("collection/q.req.yaml", REQUEST);
        assert_eq!(sent, Ok(()));
        assert_eq!(limits, DesktopOnly::default());
    }

    #[test]
    fn inherited_auth_blocks_and_inherited_scripts_are_told() {
        let inherits = format!("{REQUEST}auth: {{ type: inherit }}\n");
        let (sent, limits) = verdict("collection/signed/q.req.yaml", &inherits);
        assert_eq!(
            sent,
            Err(CoreError::new("desktop-only-auth").arg("type", "digest"))
        );
        assert!(limits.scripts);
        // Son authentification à elle suffit : seuls les scripts sont annoncés.
        let own = format!("{REQUEST}auth: {{ type: bearer, token: t }}\n");
        let (sent, limits) = verdict("collection/signed/q.req.yaml", &own);
        assert_eq!(sent, Ok(()));
        assert_eq!(
            limits,
            DesktopOnly {
                scripts: true,
                auth: None
            }
        );
    }

    #[test]
    fn other_protocols_are_refused() {
        let text = "format: 1\nid: W\nname: W\nurl: ws://h/\n";
        let (sent, _) = verdict("collection/w.ws.yaml", text);
        assert_eq!(sent, Err(CoreError::new("desktop-only")));
    }
}
