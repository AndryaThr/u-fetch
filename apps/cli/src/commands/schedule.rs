//! `ufetch schedule` : planificateur de l'OS (plan 57).

use uf_core::CoreError;
use uf_core::db::ScheduleRow;
use uf_core::schedule;

use crate::Stop;
use crate::args::ScheduleAction;
use crate::session;
use crate::ui::Ui;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |done| {
            i64::try_from(done.as_millis()).unwrap_or(i64::MAX)
        })
}

fn not_found(id: &str) -> CoreError {
    CoreError::new("schedule-unknown").arg("id", id.to_owned())
}

pub fn schedule(ui: &Ui, action: &ScheduleAction, profiles: &[String]) -> Result<(), Stop> {
    let db = schedule::open_db()?;
    match action {
        ScheduleAction::Add(args) => {
            let collections = session::collections()?;
            let place = session::locate(&args.target, &collections)?;
            let target = match &place.inside {
                Some(inside) => place.root.join(inside),
                None => place.root.clone(),
            };
            let (kind, spec) = match (&args.cron, &args.every) {
                (Some(cron), None) => {
                    schedule::parse_cron(cron)?;
                    ("cron".to_owned(), cron.clone())
                }
                (None, Some(every)) => {
                    let seconds = schedule::every_seconds(every)?;
                    ("every".to_owned(), seconds.to_string())
                }
                _ => return Err(Stop::usage(CoreError::new("schedule-needs-when"))),
            };
            let row = ScheduleRow {
                id: uf_core::collections::new_id(),
                target: target.display().to_string(),
                collection: place.root.display().to_string(),
                kind,
                spec,
                environment: args.environment.clone(),
                profile: profiles.first().cloned(),
                enabled: true,
                created_at: now_ms(),
                last_run: None,
            };
            db.add_schedule(&row)?;
            if let Err(error) = schedule::install(&row) {
                let _ = db.remove_schedule(&row.id);
                return Err(error.into());
            }
            ui.data(&row);
            if !ui.quiet {
                ui.line(&ui.text(
                    "cli-schedule-added",
                    &[("id", &row.id), ("target", &row.target)],
                ));
            }
        }
        ScheduleAction::List => {
            let rows = db.schedules()?;
            ui.data(&rows);
            if !ui.quiet {
                for row in &rows {
                    let state = if row.enabled { "enabled" } else { "disabled" };
                    let when = schedule::describe(row);
                    ui.line(&ui.text(
                        "cli-schedule-row",
                        &[
                            ("id", &row.id),
                            ("target", &row.target),
                            ("schedule", &when),
                            ("state", state),
                        ],
                    ));
                }
            }
        }
        ScheduleAction::Disable { id } | ScheduleAction::Enable { id } => {
            let enabled = matches!(action, ScheduleAction::Enable { .. });
            let row = db.schedule(id)?.ok_or_else(|| not_found(id))?;
            schedule::set_enabled(&row, enabled)?;
            db.set_schedule_enabled(id, enabled)?;
            ui.data(&serde_json::json!({ "id": id, "enabled": enabled }));
        }
        ScheduleAction::Remove { id } => {
            let row = db.schedule(id)?.ok_or_else(|| not_found(id))?;
            if let Err(error) = schedule::uninstall(&row) {
                // La tâche OS peut déjà être absente : le registre est nettoyé quand même.
                let _ = error;
            }
            db.remove_schedule(id)?;
            ui.data(&serde_json::json!({ "id": id, "removed": true }));
        }
        ScheduleAction::Runs { id } => {
            if db.schedule(id)?.is_none() {
                return Err(not_found(id).into());
            }
            let files: Vec<String> = schedule::reports(id)
                .iter()
                .map(|path| path.display().to_string())
                .collect();
            ui.data(&serde_json::json!({ "id": id, "reports": files }));
            if !ui.quiet {
                for file in &files {
                    ui.line(file);
                }
            }
        }
    }
    Ok(())
}
