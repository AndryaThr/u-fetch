//! Moteur git du poste : la CLI `git` (credential helpers et agent SSH gérés par git).

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use uf_model::CoreError;

use crate::askpass::{Desk, cancelled, kill_tree};
use crate::{Output, Progress, failed, parse_progress};

/// Commande `git` en locale `C`, sans invite de terminal ni fenêtre de console.
pub(crate) fn git(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn spawn_error(args: &[&str], err: std::io::Error) -> CoreError {
    if err.kind() == std::io::ErrorKind::NotFound {
        CoreError::new("git-not-found")
    } else {
        failed(args, err.to_string())
    }
}

fn finished(out: std::process::Output) -> Output {
    Output {
        code: out.status.code().unwrap_or(-1),
        stdout: out.stdout,
        stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
    }
}

/// Lance `command` jusqu'au bout ; ses questions vont à l'application.
fn complete(
    dir: &Path,
    args: &[&str],
    command: &mut Command,
    input: &[u8],
) -> Result<Output, CoreError> {
    let desk = Desk::open(dir, dir.to_string_lossy().into_owned());
    desk.dress(command);
    if !input.is_empty() {
        command.stdin(Stdio::piped());
    }
    let mut child = command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| spawn_error(args, e))?;
    desk.started(&child);
    let stdin = child.stdin.take();
    // Écrit à part : les deux tubes pourraient se remplir et se bloquer.
    let out = std::thread::scope(|scope| {
        if let Some(mut stdin) = stdin {
            scope.spawn(move || stdin.write_all(input));
        }
        child.wait_with_output()
    })
    .map(finished)
    .map_err(|e| failed(args, e.to_string()))?;
    if cancelled() && !out.success() {
        return Err(CoreError::new("git-cancelled"));
    }
    Ok(out)
}

pub(crate) fn output(dir: &Path, args: &[&str], input: &[u8]) -> Result<Output, CoreError> {
    complete(dir, args, &mut git(dir), input)
}

/// Rebase piloté par les éditeurs de `state` (voir [`crate::rebase`]).
pub(crate) fn rebase(dir: &Path, args: &[&str], state: &Path) -> Result<Output, CoreError> {
    let editor = |name: &str| crate::rebase::editor_command(&state.join(name));
    let mut command = git(dir);
    command
        .env("GIT_SEQUENCE_EDITOR", editor("sequence-editor.sh"))
        .env("GIT_EDITOR", editor("message-editor.sh"));
    complete(dir, args, &mut command, &[])
}

/// Adresse à montrer : un mot de passe écrit dedans n'y paraît pas.
fn without_password(url: &str) -> String {
    match (url.find("://"), url.rfind('@')) {
        (Some(scheme), Some(at)) if at > scheme => {
            format!("{}{}", &url[..scheme + 3], &url[at + 1..])
        }
        _ => url.to_owned(),
    }
}

pub(crate) fn clone(
    url: &str,
    dir: &Path,
    progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<(), CoreError> {
    let parent = dir.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| failed(&["clone"], e.to_string()))?;
    let target = dir.to_string_lossy().into_owned();
    let args = ["clone", "--progress", "--", url, &target];
    let desk = Desk::open(parent, without_password(url));
    let mut command = git(parent);
    desk.dress(&mut command);
    let mut child = command
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| spawn_error(&args, e))?;
    desk.started(&child);
    let mut stderr = child.stderr.take().expect("stderr capturé");
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let reader = std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        let mut pending = Vec::new();
        let mut all = String::new();
        while let Ok(n) = stderr.read(&mut buf) {
            if n == 0 {
                break;
            }
            for &b in &buf[..n] {
                if b == b'\r' || b == b'\n' {
                    let line = String::from_utf8_lossy(&pending).into_owned();
                    pending.clear();
                    if !line.is_empty() {
                        all.push_str(&line);
                        all.push('\n');
                        let _ = tx.send(line);
                    }
                } else {
                    pending.push(b);
                }
            }
        }
        all.push_str(&String::from_utf8_lossy(&pending));
        all
    });
    let status = loop {
        while let Ok(line) = rx.try_recv() {
            if let Some(p) = parse_progress(&line) {
                progress(p);
            }
        }
        if cancel.load(Ordering::Relaxed) || cancelled() {
            // Avec le ssh qu'il a lancé, qui tiendrait sinon le tube ouvert.
            kill_tree(child.id());
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            let _ = std::fs::remove_dir_all(dir);
            return Err(CoreError::new("git-cancelled"));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(failed(&args, e.to_string())),
        }
    };
    let log = reader.join().unwrap_or_default();
    while let Ok(line) = rx.try_recv() {
        if let Some(p) = parse_progress(&line) {
            progress(p);
        }
    }
    if status.success() {
        Ok(())
    } else {
        let message = log
            .lines()
            .filter(|l| parse_progress(l).is_none())
            .collect::<Vec<_>>()
            .join("\n");
        Err(failed(&args[..2], message.trim().to_owned()))
    }
}
