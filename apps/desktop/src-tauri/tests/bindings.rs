//! Les bindings TypeScript commités doivent correspondre aux types Rust.
//! `UF_UPDATE_GENERATED=1` les réécrit (c'est ce que fait `cargo xtask gen`).

use std::path::Path;

#[test]
fn bindings_are_up_to_date() {
    let generated = uf_desktop::bindings().expect("génération des bindings");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let files = [
        (root.join("apps/desktop/src/bindings.ts"), generated.desktop),
        (root.join("packages/ui/src/bindings.ts"), generated.ui),
    ];
    let update = std::env::var_os("UF_UPDATE_GENERATED").is_some();
    for (path, content) in files {
        if update {
            std::fs::write(&path, &content).expect("écriture des bindings");
        } else {
            let current = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(
                current == content,
                "{} est périmé : lancer `cargo xtask gen`",
                path.display()
            );
        }
    }
}
