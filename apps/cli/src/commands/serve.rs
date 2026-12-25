//! `ufetch serve` : agent local de l'interface web, ou relais d'équipe (plan 67).

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::json;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uf_agent::{Options, Running, relay};
use uf_core::CoreError;

use crate::Stop;
use crate::args::ServeArgs;
use crate::session;
use crate::ui::Ui;

pub fn serve(ui: &Ui, args: &ServeArgs) -> Result<(), Stop> {
    let running = if args.relay {
        start_relay(ui, args)?
    } else {
        start_agent(ui, args)?
    };
    let stop = session::interruption();
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(running);
    Ok(())
}

fn start_agent(ui: &Ui, args: &ServeArgs) -> Result<Running, Stop> {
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
    Ok(running)
}

fn start_relay(ui: &Ui, args: &ServeArgs) -> Result<Running, Stop> {
    let path = args
        .tokens
        .as_deref()
        .ok_or_else(|| CoreError::new("relay-tokens-missing"))?;
    let members = std::fs::read_to_string(path).map_err(|e| {
        CoreError::new("relay-tokens-unreadable")
            .arg("path", path.display().to_string())
            .arg("message", e.to_string())
    })?;
    let running = relay::start(relay::Options {
        listen: (args.host, args.port).into(),
        hosts: args.allowed_hosts.clone(),
        members: relay::members(&members)?,
        origins: args.allow_origin.clone(),
        // Sur la sortie d'erreur : l'équipe la garde où elle veut.
        journal: Arc::new(|line| {
            let now = OffsetDateTime::now_utc().replace_nanosecond(0).ok();
            let now = now.and_then(|now| now.format(&Rfc3339).ok());
            eprintln!("{} {line}", now.unwrap_or_default());
        }),
    })?;
    if ui.human() {
        ui.line(&ui.text("serve-relay-listening", &[("url", running.url())]));
        ui.line(&ui.text("serve-relay-token", &[("url", running.url())]));
    } else {
        ui.data(&json!({ "url": running.url(), "port": running.port() }));
    }
    Ok(running)
}
