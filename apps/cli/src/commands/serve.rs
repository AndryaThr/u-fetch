//! `ufetch serve` : agent local de l'interface web (plan 67).

use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::json;
use uf_agent::Options;

use crate::Stop;
use crate::args::ServeArgs;
use crate::session;
use crate::ui::Ui;

pub fn serve(ui: &Ui, args: &ServeArgs) -> Result<(), Stop> {
    let options = Options {
        port: args.port,
        origins: args.allow_origin.clone(),
    };
    let running = uf_agent::start(uf_app::start, uf_app::commands(), options)?;
    if ui.human() {
        ui.line(&ui.text("serve-listening", &[("url", &running.link())]));
        ui.line(&ui.text("serve-token", &[]));
    } else {
        ui.data(&json!({
            "url": running.url(),
            "port": running.port(),
            "token": running.token(),
            "link": running.link(),
        }));
    }
    let stop = session::interruption();
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(running);
    Ok(())
}
