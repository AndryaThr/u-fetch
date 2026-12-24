//! `ufetch mock` : sert les exemples, la spec et les règles de la collection.

use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::json;
use uf_core::tree::Tree;
use uf_mock::{MockServer, Options};

use crate::args::MockArgs;
use crate::session;
use crate::ui::Ui;
use crate::Stop;

pub fn mock(ui: &Ui, args: &MockArgs) -> Result<(), Stop> {
    let collections = session::collections()?;
    let root = session::root(&args.collection, &collections)?;
    let tree = Tree::open(&root);
    tree.reconcile()?;
    let options = Options {
        host: args.host.clone(),
        port: args.port,
        record: args.record.clone(),
        ..Options::default()
    };
    let running = MockServer::load(&tree, options)?.start()?;
    if ui.human() {
        let url = running.url().to_owned();
        let port = running.port().to_string();
        ui.line(&ui.text("mock-listening", &[("url", &url), ("port", &port)]));
    } else {
        ui.data(&json!({
            "url": running.url(),
            "host": running.host(),
            "port": running.port(),
        }));
    }
    let stop = session::interruption();
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(running);
    Ok(())
}
