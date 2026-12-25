//! Les bindings TypeScript commités doivent correspondre aux types Rust.
//! `UF_UPDATE_GENERATED=1` les réécrit (c'est ce que fait `cargo xtask gen`).

use std::path::Path;

#[test]
fn bindings_are_up_to_date() {
    let generated = uf_app::bindings().expect("génération des bindings");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/ui/src/bindings.ts");
    if std::env::var_os("UF_UPDATE_GENERATED").is_some() {
        std::fs::write(&path, &generated).expect("écriture des bindings");
        return;
    }
    let current = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        current == generated,
        "{} est périmé : lancer `cargo xtask gen`",
        path.display()
    );
}
