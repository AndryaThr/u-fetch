//! Jetons OAuth 2 chiffrés (plan 28) : aucun jeton en clair sur disque.

use uf_auth::oauth2::Tokens;
use uf_core::db::LocalDb;
use uf_core::oauth_tokens;
use uf_core::secrets::MemSecretStore;

fn tokens() -> Tokens {
    Tokens {
        access_token: "super-secret-access-token".into(),
        refresh_token: Some("super-secret-refresh-token".into()),
        token_type: "Bearer".into(),
        expires_at: Some(1_760_000_000_000),
        scope: Some("read write".into()),
    }
}

#[test]
fn tokens_roundtrip_encrypted_and_never_appear_in_the_database_file() {
    let dir = std::env::temp_dir().join(format!("uf-oauth-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".ufetch")).unwrap();
    let path = dir.join(".ufetch").join("local.db");
    let db = LocalDb::open(&path).unwrap();
    let secrets = MemSecretStore::new();
    oauth_tokens::save(&db, &secrets, "C1", "item/R1", &tokens()).unwrap();

    let loaded = oauth_tokens::load(&db, &secrets, "C1", "item/R1")
        .unwrap()
        .unwrap();
    assert_eq!(loaded, tokens());
    assert!(secrets.contains(oauth_tokens::MASTER_KEY));
    let raw = std::fs::read(&path).unwrap();
    assert!(
        !raw.windows(b"super-secret".len())
            .any(|window| window == b"super-secret")
    );
    let stored = db.oauth_token_get("C1", "item/R1").unwrap().unwrap();
    assert!(
        !stored
            .access_token
            .windows(b"super-secret".len())
            .any(|window| window == b"super-secret")
    );
    assert_ne!(stored.access_token, b"super-secret-access-token");

    // Un autre emplacement de la même collection est indépendant.
    assert!(
        oauth_tokens::load(&db, &secrets, "C1", "item/R2")
            .unwrap()
            .is_none()
    );
    assert_eq!(oauth_tokens::list(&db, &secrets, "C1").unwrap().len(), 1);
    assert!(oauth_tokens::delete(&db, "C1", "item/R1").unwrap());
    assert!(
        oauth_tokens::load(&db, &secrets, "C1", "item/R1")
            .unwrap()
            .is_none()
    );
    let _ = std::fs::remove_dir_all(&dir);
}
