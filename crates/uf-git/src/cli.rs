//! Moteur git du poste : la CLI `git` (credential helpers et agent SSH gérés par git).

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use uf_model::CoreError;

use crate::{Output, Progress, failed, parse_progress};

/// Commande `git` en locale `C`, sans invite de terminal ni fenêtre de console.
fn git(dir: &Path) -> Command {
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

pub(crate) fn output(dir: &Path, args: &[&str], input: &[u8]) -> Result<Output, CoreError> {
    if input.is_empty() {
        return git(dir)
            .args(args)
            .output()
            .map(finished)
            .map_err(|e| spawn_error(args, e));
    }
    let mut child = git(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| spawn_error(args, e))?;
    let Some(mut stdin) = child.stdin.take() else {
        return Err(failed(args, "no stdin"));
    };
    // Écrit à part : les deux tubes pourraient se remplir et se bloquer.
    std::thread::scope(|scope| {
        scope.spawn(move || stdin.write_all(input));
        child.wait_with_output()
    })
    .map(finished)
    .map_err(|e| failed(args, e.to_string()))
}

/// Rebase piloté par les éditeurs de `state` (voir [`crate::rebase`]).
pub(crate) fn rebase(dir: &Path, args: &[&str], state: &Path) -> Result<Output, CoreError> {
    let editor = |name: &str| crate::rebase::editor_command(&state.join(name));
    git(dir)
        .args(args)
        .env("GIT_SEQUENCE_EDITOR", editor("sequence-editor.sh"))
        .env("GIT_EDITOR", editor("message-editor.sh"))
        .output()
        .map(finished)
        .map_err(|e| spawn_error(args, e))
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
    let mut child = git(parent)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| spawn_error(&args, e))?;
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
        if cancel.load(Ordering::Relaxed) {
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
