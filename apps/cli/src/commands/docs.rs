//! `ufetch docs` : documentation HTML statique d'une collection (plan 56).

use uf_core::tree::Tree;

use crate::Stop;
use crate::args::DocsArgs;
use crate::session;
use crate::ui::Ui;

pub fn docs(ui: &Ui, args: &DocsArgs) -> Result<(), Stop> {
    let place = session::locate(&args.target, &session::collections()?)?;
    let tree = Tree::open(&place.root);
    tree.reconcile()?;
    let summary = uf_core::docs::export(&tree, &args.output)?;
    let path = args.output.display().to_string();
    ui.data(&serde_json::json!({
        "path": path,
        "requests": summary.requests,
        "pages": summary.pages,
        "files": summary.files,
    }));
    if !ui.quiet {
        let requests = summary.requests.to_string();
        ui.line(&ui.text("cli-docs-done", &[("path", &path), ("requests", &requests)]));
    }
    Ok(())
}
