//! Planificateur (plan 57) : registre local, conversion cron → systemd et
//! déclencheurs Windows, installation dans le planificateur de l'OS.

#[cfg(any(windows, target_os = "linux"))]
use std::path::Path;
use std::path::PathBuf;
#[cfg(any(windows, target_os = "linux"))]
use std::process::Command;

use uf_db::{Db, ScheduleRow};
use uf_model::CoreError;

/// Dossier des rapports des planifications.
pub fn schedules_dir() -> PathBuf {
    crate::paths::data_dir().join("schedules")
}

/// Base globale (registre des planifications).
pub fn open_db() -> Result<Db, CoreError> {
    Db::open(&crate::collections::global_db_path())
}

/// Dossier d'une planification (`<données>/schedules/<id>/`).
pub fn dir_of(id: &str) -> PathBuf {
    schedules_dir().join(id)
}

/// Noms des fichiers de rapport d'une planification, du plus récent au plus ancien.
pub fn reports(id: &str) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir_of(id))
        .map(|dir| {
            dir.filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with("report-"))
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files.reverse();
    files
}

/// Une expression cron à 5 champs (sous-ensemble : `*`, listes, plages, pas).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    pub minutes: Vec<u8>,
    pub hours: Vec<u8>,
    pub days: Vec<u8>,
    pub months: Vec<u8>,
    pub weekdays: Vec<u8>,
}

fn cron_field(text: &str, min: u8, max: u8) -> Result<Vec<u8>, CoreError> {
    let bad = || CoreError::new("schedule-cron-invalid").arg("field", text.to_owned());
    let mut out: Vec<u8> = Vec::new();
    for part in text.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((range, step)) => (range, step.parse::<u8>().map_err(|_| bad())?),
            None => (part, 1),
        };
        if step == 0 {
            return Err(bad());
        }
        let (start, end) = if range == "*" {
            (min, max)
        } else if let Some((a, b)) = range.split_once('-') {
            (
                a.parse::<u8>().map_err(|_| bad())?,
                b.parse::<u8>().map_err(|_| bad())?,
            )
        } else {
            let value = range.parse::<u8>().map_err(|_| bad())?;
            (value, value)
        };
        if start < min || end > max || start > end {
            return Err(bad());
        }
        let mut value = start;
        while value <= end {
            out.push(value);
            match value.checked_add(step) {
                Some(next) if next > value => value = next,
                _ => break,
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    if out.is_empty() {
        return Err(bad());
    }
    Ok(out)
}

/// Lit une expression cron à cinq champs (`minute heure jour mois jour-semaine`).
pub fn parse_cron(expr: &str) -> Result<Cron, CoreError> {
    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() != 5 {
        return Err(CoreError::new("schedule-cron-invalid").arg("field", expr.to_owned()));
    }
    let mut weekdays = cron_field(fields[4], 0, 7)?;
    for day in &mut weekdays {
        if *day == 7 {
            *day = 0;
        }
    }
    weekdays.sort_unstable();
    weekdays.dedup();
    Ok(Cron {
        minutes: cron_field(fields[0], 0, 59)?,
        hours: cron_field(fields[1], 0, 23)?,
        days: cron_field(fields[2], 1, 31)?,
        months: cron_field(fields[3], 1, 12)?,
        weekdays,
    })
}

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const SCHTASK_DAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

impl Cron {
    fn all_weekdays(&self) -> bool {
        self.weekdays.len() == 7
    }
    fn all_days(&self) -> bool {
        self.days.len() == 31
    }
    fn all_months(&self) -> bool {
        self.months.len() == 12
    }
    fn all_hours(&self) -> bool {
        self.hours.len() == 24
    }

    /// Expression `OnCalendar` de systemd.
    pub fn systemd(&self) -> Result<String, CoreError> {
        if !self.all_months() {
            // Les mois ne sont pas exprimables simplement dans OnCalendar : plage de mois.
            let months = self
                .months
                .iter()
                .map(|m| format!("{m:02}"))
                .collect::<Vec<_>>()
                .join(",");
            let hours = self
                .hours
                .iter()
                .map(|h| format!("{h:02}"))
                .collect::<Vec<_>>()
                .join(",");
            let minutes = self
                .minutes
                .iter()
                .map(|m| format!("{m:02}"))
                .collect::<Vec<_>>()
                .join(",");
            let days = self
                .days
                .iter()
                .map(|d| format!("{d:02}"))
                .collect::<Vec<_>>()
                .join(",");
            return Ok(format!("*-{months}-{days} {hours}:{minutes}:00"));
        }
        let hours = self
            .hours
            .iter()
            .map(|h| format!("{h:02}"))
            .collect::<Vec<_>>()
            .join(",");
        let minutes = self
            .minutes
            .iter()
            .map(|m| format!("{m:02}"))
            .collect::<Vec<_>>()
            .join(",");
        let time = format!("{hours}:{minutes}:00");
        let days = self
            .days
            .iter()
            .map(|d| format!("{d:02}"))
            .collect::<Vec<_>>()
            .join(",");
        if !self.all_weekdays() {
            let names: Vec<&str> = self
                .weekdays
                .iter()
                .map(|d| WEEKDAYS[*d as usize])
                .collect();
            let date = if self.all_days() {
                "*-*-*".to_owned()
            } else {
                format!("*-{days}-*")
            };
            return Ok(format!("{} {date} {time}", names.join(",")));
        }
        let date = if self.all_days() {
            "*-*-*".to_owned()
        } else {
            format!("*-{days}-*")
        };
        Ok(format!("{date} {time}"))
    }

    /// Arguments de `schtasks /Create` pour Windows.
    pub fn windows(&self) -> Result<Vec<String>, CoreError> {
        let unsupported = || CoreError::new("schedule-cron-windows-unsupported");
        let at = |hour: u8, minute: u8| format!("{hour:02}:{minute:02}");
        if !self.all_months() {
            return Err(unsupported());
        }
        // Toutes les N minutes : minutes régulières, toutes les heures, tous les jours.
        if self.all_hours() && self.all_days() && self.all_weekdays() && self.minutes.len() > 1 {
            let step = self.minutes[1] - self.minutes[0];
            let regular = self
                .minutes
                .windows(2)
                .all(|pair| pair[1] - pair[0] == step);
            if regular && step > 0 && 60 % step == 0 && self.minutes.first() == Some(&0) {
                return Ok(vec![
                    "/SC".into(),
                    "MINUTE".into(),
                    "/MO".into(),
                    step.to_string(),
                ]);
            }
            return Err(unsupported());
        }
        if self.hours.len() == 1 && self.minutes.len() == 1 {
            let time = at(self.hours[0], self.minutes[0]);
            if self.all_days() && self.all_weekdays() {
                return Ok(vec!["/SC".into(), "DAILY".into(), "/ST".into(), time]);
            }
            if self.all_days() && !self.all_weekdays() {
                let days: Vec<&str> = self
                    .weekdays
                    .iter()
                    .map(|d| SCHTASK_DAYS[*d as usize])
                    .collect();
                return Ok(vec![
                    "/SC".into(),
                    "WEEKLY".into(),
                    "/D".into(),
                    days.join(","),
                    "/ST".into(),
                    time,
                ]);
            }
            if !self.all_days() && self.all_weekdays() {
                let days: Vec<String> = self.days.iter().map(u8::to_string).collect();
                return Ok(vec![
                    "/SC".into(),
                    "MONTHLY".into(),
                    "/D".into(),
                    days.join(","),
                    "/ST".into(),
                    time,
                ]);
            }
            return Err(unsupported());
        }
        if self.hours.len() == 1 && self.minutes.len() == 1 {
            return Err(unsupported());
        }
        Err(unsupported())
    }
}

/// `--every 15m` : secondes positives, arrondies à la minute pour Windows.
pub fn every_seconds(text: &str) -> Result<u64, CoreError> {
    let text = text.trim();
    let at = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(at);
    let value: u64 = number
        .parse()
        .map_err(|_| CoreError::new("schedule-every-invalid").arg("value", text.to_owned()))?;
    let factor = match unit {
        "" | "s" => 1,
        "m" => 60,
        "h" => 3600,
        _ => return Err(CoreError::new("schedule-every-invalid").arg("value", text.to_owned())),
    };
    value
        .checked_mul(factor)
        .filter(|seconds| *seconds > 0)
        .ok_or_else(|| CoreError::new("schedule-every-invalid").arg("value", text.to_owned()))
}

#[cfg(any(windows, test))]
fn windows_every(seconds: u64) -> Vec<String> {
    let minutes = seconds.div_ceil(60).max(1);
    vec![
        "/SC".into(),
        "MINUTE".into(),
        "/MO".into(),
        minutes.to_string(),
    ]
}

#[cfg(windows)]
fn windows_task(id: &str) -> String {
    format!("ufetch-{id}")
}

/// Ligne de commande du `ufetch run` planifié.
pub fn run_command(row: &ScheduleRow) -> (String, Vec<String>) {
    let exe = std::env::current_exe()
        .ok()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "ufetch".to_owned());
    let mut args = vec![
        "run".to_owned(),
        row.target.clone(),
        "--report-dir".to_owned(),
        dir_of(&row.id).display().to_string(),
    ];
    if let Some(environment) = &row.environment {
        args.push("--environment".into());
        args.push(environment.clone());
    }
    if let Some(profile) = &row.profile {
        args.push("--profile".into());
        args.push(profile.clone());
    }
    (exe, args)
}

#[cfg(windows)]
fn windows_quote(text: &str) -> String {
    if text.contains(' ') || text.contains('&') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

#[cfg(any(windows, target_os = "linux"))]
fn check_status(
    program: &str,
    args: &[String],
    output: std::process::Output,
) -> Result<(), CoreError> {
    if output.status.success() {
        return Ok(());
    }
    Err(CoreError::new("schedule-os-failed")
        .arg("command", format!("{program} {}", args.join(" ")))
        .arg(
            "message",
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ))
}

/// Installe la planification dans l'OS (Windows : Planificateur de tâches).
#[cfg(windows)]
pub fn install(row: &ScheduleRow) -> Result<(), CoreError> {
    let dir = dir_of(&row.id);
    std::fs::create_dir_all(&dir).map_err(|error| io(&dir, &error))?;
    let (exe, args) = run_command(row);
    let line = format!(
        "@echo off\r\n{} {}\r\n",
        windows_quote(&exe),
        args.iter()
            .map(|arg| windows_quote(arg))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let script = dir.join("run.cmd");
    std::fs::write(&script, line).map_err(|error| io(&script, &error))?;
    let trigger = if row.kind == "cron" {
        parse_cron(&row.spec)?.windows()?
    } else {
        let seconds: u64 = row.spec.parse().unwrap_or(60);
        windows_every(seconds)
    };
    let mut args: Vec<String> = vec![
        "/Create".into(),
        "/F".into(),
        "/TN".into(),
        windows_task(&row.id),
        "/TR".into(),
        script.display().to_string(),
    ];
    args.extend(trigger);
    let output = Command::new("schtasks")
        .args(&args)
        .output()
        .map_err(|error| io(Path::new("schtasks"), &error))?;
    check_status("schtasks", &args, output)
}

/// Désactive ou réactive la tâche Windows.
#[cfg(windows)]
pub fn set_enabled(row: &ScheduleRow, enabled: bool) -> Result<(), CoreError> {
    let args: Vec<String> = vec![
        "/Change".into(),
        "/TN".into(),
        windows_task(&row.id),
        if enabled { "/ENABLE" } else { "/DISABLE" }.into(),
    ];
    let output = Command::new("schtasks")
        .args(&args)
        .output()
        .map_err(|error| io(Path::new("schtasks"), &error))?;
    check_status("schtasks", &args, output)
}

/// Retire la tâche Windows.
#[cfg(windows)]
pub fn uninstall(row: &ScheduleRow) -> Result<(), CoreError> {
    let task = windows_task(&row.id);
    let args: Vec<String> = ["/Delete", "/TN", task.as_str(), "/F"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let output = Command::new("schtasks")
        .args(&args)
        .output()
        .map_err(|error| io(Path::new("schtasks"), &error))?;
    check_status("schtasks", &args, output)?;
    let _ = std::fs::remove_dir_all(dir_of(&row.id));
    Ok(())
}

#[cfg(any(windows, target_os = "linux"))]
fn io(path: &Path, error: &std::io::Error) -> CoreError {
    CoreError::new("io")
        .arg("path", path.display().to_string())
        .arg("message", error.to_string())
}

#[cfg(target_os = "linux")]
fn systemd_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        })
        .join("systemd/user")
}

#[cfg(target_os = "linux")]
fn systemctl(args: &[&str]) -> Result<(), CoreError> {
    let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
    let output = Command::new("systemctl")
        .arg("--user")
        .args(&args)
        .output()
        .map_err(|error| io(Path::new("systemctl"), &error))?;
    check_status("systemctl", &args, output)
}

/// Argument d'`ExecStart` : `%` et `$` y sont des substitutions.
#[cfg(target_os = "linux")]
fn systemd_quote(text: &str) -> String {
    let escaped = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%")
        .replace('$', "$$");
    format!("\"{escaped}\"")
}

#[cfg(target_os = "linux")]
fn unit_names(id: &str) -> (String, String) {
    (format!("ufetch-{id}.service"), format!("ufetch-{id}.timer"))
}

/// Installe la planification (Linux : timer systemd utilisateur).
#[cfg(target_os = "linux")]
pub fn install(row: &ScheduleRow) -> Result<(), CoreError> {
    let dir = dir_of(&row.id);
    std::fs::create_dir_all(&dir).map_err(|error| io(&dir, &error))?;
    let units = systemd_dir();
    std::fs::create_dir_all(&units).map_err(|error| io(&units, &error))?;
    let (exe, args) = run_command(row);
    let exec = std::iter::once(exe)
        .chain(args)
        .map(|part| systemd_quote(&part))
        .collect::<Vec<_>>()
        .join(" ");
    let (service, timer) = unit_names(&row.id);
    let service_text = format!(
        "[Unit]\nDescription=uFetch schedule {id}\n\n[Service]\nType=oneshot\nExecStart={exec}\n",
        id = row.id
    );
    let schedule_line = if row.kind == "cron" {
        format!("OnCalendar={}", parse_cron(&row.spec)?.systemd()?)
    } else {
        let seconds: u64 = row.spec.parse().unwrap_or(60);
        format!("OnUnitActiveSec={seconds}s\nOnActiveSec={seconds}s")
    };
    let timer_text = format!(
        "[Unit]\nDescription=uFetch schedule {id}\n\n[Timer]\n{schedule_line}\nAccuracySec=1s\nPersistent=true\n\n[Install]\nWantedBy=timers.target\n",
        id = row.id
    );
    std::fs::write(units.join(&service), service_text).map_err(|error| io(&units, &error))?;
    std::fs::write(units.join(&timer), timer_text).map_err(|error| io(&units, &error))?;
    systemctl(&["daemon-reload"])?;
    systemctl(&["enable", "--now", &timer])?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn set_enabled(row: &ScheduleRow, enabled: bool) -> Result<(), CoreError> {
    let (_, timer) = unit_names(&row.id);
    if enabled {
        systemctl(&["enable", "--now", &timer])
    } else {
        systemctl(&["disable", "--now", &timer])
    }
}

#[cfg(target_os = "linux")]
pub fn uninstall(row: &ScheduleRow) -> Result<(), CoreError> {
    let (service, timer) = unit_names(&row.id);
    let _ = systemctl(&["disable", "--now", &timer]);
    let units = systemd_dir();
    let _ = std::fs::remove_file(units.join(&service));
    let _ = std::fs::remove_file(units.join(&timer));
    let _ = systemctl(&["daemon-reload"]);
    let _ = std::fs::remove_dir_all(dir_of(&row.id));
    Ok(())
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn install(_row: &ScheduleRow) -> Result<(), CoreError> {
    Err(CoreError::new("schedule-os-unsupported"))
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn set_enabled(_row: &ScheduleRow, _enabled: bool) -> Result<(), CoreError> {
    Err(CoreError::new("schedule-os-unsupported"))
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn uninstall(_row: &ScheduleRow) -> Result<(), CoreError> {
    Err(CoreError::new("schedule-os-unsupported"))
}

/// Ce que planifie une ligne : texte lisible pour `ufetch schedule list`.
pub fn describe(row: &ScheduleRow) -> String {
    if row.kind == "cron" {
        row.spec.clone()
    } else {
        format!("every {}s", row.spec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cron_systemd_conversions() {
        let daily = parse_cron("0 2 * * *").unwrap();
        assert_eq!(daily.systemd().unwrap(), "*-*-* 02:00:00");
        let weekly = parse_cron("30 9 * * 1,3").unwrap();
        assert_eq!(weekly.systemd().unwrap(), "Mon,Wed *-*-* 09:30:00");
        let monthly = parse_cron("15 4 1,15 * *").unwrap();
        assert_eq!(monthly.systemd().unwrap(), "*-01,15-* 04:15:00");
        let step = parse_cron("*/15 * * * *").unwrap();
        assert_eq!(
            step.systemd().unwrap(),
            "*-*-* 00,01,02,03,04,05,06,07,08,09,10,11,12,13,14,15,16,17,18,19,20,21,22,23:00,15,30,45:00"
        );
    }

    #[test]
    fn cron_windows_conversions() {
        let daily = parse_cron("0 2 * * *").unwrap().windows().unwrap();
        assert_eq!(daily, ["/SC", "DAILY", "/ST", "02:00"]);
        let weekly = parse_cron("30 9 * * 1,3").unwrap().windows().unwrap();
        assert_eq!(weekly, ["/SC", "WEEKLY", "/D", "MON,WED", "/ST", "09:30"]);
        let monthly = parse_cron("15 4 1,15 * *").unwrap().windows().unwrap();
        assert_eq!(monthly, ["/SC", "MONTHLY", "/D", "1,15", "/ST", "04:15"]);
        let step = parse_cron("*/15 * * * *").unwrap().windows().unwrap();
        assert_eq!(step, ["/SC", "MINUTE", "/MO", "15"]);
        assert_eq!(
            parse_cron("1,2 3 * * *")
                .unwrap()
                .windows()
                .unwrap_err()
                .code,
            "schedule-cron-windows-unsupported"
        );
        // 7 = dimanche, comme en cron classique.
        assert_eq!(
            parse_cron("0 0 * * 7").unwrap().windows().unwrap(),
            ["/SC", "WEEKLY", "/D", "SUN", "/ST", "00:00"]
        );
    }

    #[test]
    fn invalid_cron_is_rejected() {
        for bad in [
            "",
            "* * * *",
            "60 * * * *",
            "* 24 * * *",
            "* * 0 * *",
            "*/0 * * * *",
        ] {
            assert_eq!(
                parse_cron(bad).unwrap_err().code,
                "schedule-cron-invalid",
                "{bad}"
            );
        }
    }

    #[test]
    fn every_is_parsed_and_rounded_up() {
        assert_eq!(every_seconds("15m").unwrap(), 900);
        assert_eq!(every_seconds("1h").unwrap(), 3600);
        assert_eq!(every_seconds("90s").unwrap(), 90);
        assert!(every_seconds("0s").is_err());
        assert_eq!(windows_every(90), ["/SC", "MINUTE", "/MO", "2"]);
    }
}
