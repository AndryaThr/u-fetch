//! `ufetch docs` : documentation HTML statique d'une collection (plan 56).

use uf_core::secrets::KeyringStore;
use uf_core::tree::Tree;

use crate::Stop;
use crate::args::DocsArgs;
use crate::session;
use crate::ui::Ui;

pub fn docs(ui: &Ui, args: &DocsArgs) -> Result<(), Stop> {
    let collections = session::collections()?;
    let place = session::locate(&args.target, &collections)?;
    let tree = Tree::open(&place.root);
    tree.reconcile()?;
    let secrets: Vec<String> = uf_core::variables::collection_secrets(
        &tree,
        &collections.globals()?,
        &KeyringStore::new(),
        &session::collection_id(&place.root)?,
        &[],
    )?
    .into_iter()
    .collect();
    let summary = uf_core::docs::export(&tree, &args.output, &secrets)?;
    let path = args.output.display().to_string();
    ui.data(&serde_json::json!({
        "path": path,
        "requests": summary.requests,
        "pages": summary.pages,
        "files": summary.files,
    }));
    if !ui.quiet {
        let requests = summary.requests.to_string();
        ui.line(&ui.text("docs-done", &[("path", &path), ("requests", &requests)]));
    }
    Ok(())
}
