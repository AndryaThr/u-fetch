//! Serveur MCP lancé par nous : processus, sorties et transport stdio.

use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use rmcp::RoleClient;
use rmcp::model::ServerJsonRpcMessage;
use rmcp::service::{RxJsonRpcMessage, TxJsonRpcMessage};
use rmcp::transport::Transport;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::mpsc;
use uf_model::CoreError;

use super::super::system;
use super::{McpProcess, Wire};

/// Délai laissé au serveur pour finir quand son entrée se ferme.
const EXIT_GRACE: Duration = Duration::from_secs(2);

/// Processus du serveur. Abandonné, il est tué avec ses descendants, même si
/// l'application s'arrête brutalement (Windows : Job Object ; Linux : signal de mort
/// du parent, pour le processus lui-même).
pub struct Server {
    child: Child,
    _tree: process::Tree,
}

/// Une ligne, ou `None` à la fin. Au-delà de `limit`, erreur.
async fn read_line(
    reader: &mut (impl AsyncBufRead + Unpin),
    limit: usize,
) -> std::io::Result<Option<String>> {
    let mut line = Vec::new();
    let read = (&mut *reader)
        .take(limit as u64 + 1)
        .read_until(b'\n', &mut line)
        .await?;
    if read == 0 {
        return Ok(None);
    }
    if line.last() != Some(&b'\n') && read > limit {
        return Err(std::io::Error::other("too large"));
    }
    Ok(Some(String::from_utf8_lossy(&line).trim_end().to_owned()))
}

impl Server {
    /// Lance le serveur ; sa sortie d'erreur va au journal.
    pub fn start(spec: &McpProcess, wire: &Wire, limit: usize) -> Result<(Self, Pipe), CoreError> {
        let failed = |message: String| {
            CoreError::new("mcp-spawn")
                .arg("command", spec.command.as_str())
                .arg("message", message)
        };
        let mut command = tokio::process::Command::new(process::program(&spec.command));
        command
            .args(&spec.args)
            .envs(spec.env.iter().map(|(name, value)| (name, value)))
            .current_dir(&spec.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        process::prepare(&mut command);
        let mut child = command.spawn().map_err(|e| failed(e.to_string()))?;
        let tree = process::Tree::hold(&child).map_err(|e| failed(e.to_string()))?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(stdin), Some(stdout), Some(stderr)) = pipes else {
            return Err(failed("stdio".into()));
        };
        let log = wire.session.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(stderr);
            while let Ok(Some(line)) = read_line(&mut reader, 64 * 1024).await {
                if !line.is_empty() {
                    log.push(system("stderr", line));
                }
                log.breathe().await;
            }
        });
        let (tx, lines) = mpsc::channel(16);
        let log = wire.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            loop {
                match read_line(&mut reader, limit).await {
                    Ok(Some(line)) if line.is_empty() => {}
                    Ok(Some(line)) => {
                        log.received(&line);
                        log.session.breathe().await;
                        // Une ligne qui n'est pas du JSON-RPC se voit au journal.
                        if let Ok(message) = serde_json::from_str(&line)
                            && tx.send(message).await.is_err()
                        {
                            return;
                        }
                    }
                    Ok(None) => return,
                    Err(_) => {
                        log.session.system_error(
                            &CoreError::new("realtime-too-large").arg("limit", limit),
                        );
                        return;
                    }
                }
            }
        });
        let pipe = Pipe {
            stdin: Arc::new(tokio::sync::Mutex::new(Some(stdin))),
            lines,
            wire: wire.clone(),
        };
        let server = Self { child, _tree: tree };
        Ok((server, pipe))
    }

    /// Entrée déjà fermée : attend la fin, puis tue ce qui reste.
    pub async fn stop(mut self) -> Option<i32> {
        let status = tokio::time::timeout(EXIT_GRACE, self.child.wait()).await;
        status.ok()?.ok()?.code()
    }
}

/// Transport stdio : un message par ligne.
pub struct Pipe {
    stdin: Arc<tokio::sync::Mutex<Option<ChildStdin>>>,
    lines: mpsc::Receiver<ServerJsonRpcMessage>,
    wire: Wire,
}

impl Transport<RoleClient> for Pipe {
    type Error = std::io::Error;

    fn send(
        &mut self,
        item: TxJsonRpcMessage<RoleClient>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send + 'static {
        let (stdin, wire) = (self.stdin.clone(), self.wire.clone());
        // Une tâche à part : l'envoi va au bout même si l'appelant renonce.
        let write = tokio::spawn(async move {
            let mut line = serde_json::to_string(&item)?;
            let mut stdin = stdin.lock().await;
            let pipe = stdin.as_mut().ok_or(std::io::ErrorKind::BrokenPipe)?;
            wire.sent(&line);
            line.push('\n');
            pipe.write_all(line.as_bytes()).await?;
            pipe.flush().await
        });
        async move { write.await.map_err(std::io::Error::other)? }
    }

    async fn receive(&mut self) -> Option<RxJsonRpcMessage<RoleClient>> {
        self.lines.recv().await
    }

    async fn close(&mut self) -> Result<(), Self::Error> {
        // Un serveur qui ne lit plus garde le verrou : il sera tué.
        if let Ok(mut stdin) = tokio::time::timeout(EXIT_GRACE, self.stdin.lock()).await {
            stdin.take();
        }
        Ok(())
    }
}

/// Arbre de processus du serveur : `npx` et consorts en lancent d'autres.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "Job Object de Windows, sans équivalent dans la bibliothèque standard"
)]
mod process {
    use std::ffi::OsString;
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::Path;

    use tokio::process::{Child, Command};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    /// Pas de console à l'écran.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    pub fn prepare(command: &mut Command) {
        command.creation_flags(CREATE_NO_WINDOW);
    }

    /// `npx` désigne `npx.cmd` : Windows n'essaie de lui-même que `.exe`.
    pub fn program(name: &str) -> OsString {
        let path = Path::new(name);
        if path.extension().is_none() && path.components().count() == 1 {
            let dirs = std::env::var_os("PATH").unwrap_or_default();
            for dir in std::env::split_paths(&dirs) {
                for extension in ["exe", "cmd", "bat"] {
                    let candidate = dir.join(name).with_extension(extension);
                    if candidate.is_file() {
                        return candidate.into_os_string();
                    }
                }
            }
        }
        name.into()
    }

    /// Job qui tue ses membres à la fermeture de sa dernière poignée, la nôtre :
    /// le système la ferme aussi quand l'application meurt.
    pub struct Tree {
        _job: OwnedHandle,
    }

    impl Tree {
        pub fn hold(child: &Child) -> io::Result<Self> {
            let process = child.raw_handle().ok_or(io::ErrorKind::NotFound)?;
            // SAFETY : pointeurs nuls permis ; la poignée rendue est à nous seuls.
            let job = unsafe {
                let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if raw.is_null() {
                    return Err(io::Error::last_os_error());
                }
                OwnedHandle::from_raw_handle(raw)
            };
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY : `limits` vit pendant l'appel et sa taille est la sienne ; les
            // deux poignées sont ouvertes.
            let held = unsafe {
                SetInformationJobObject(
                    job.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of_val(&limits) as u32,
                ) != 0
                    && AssignProcessToJobObject(job.as_raw_handle(), process) != 0
            };
            if held {
                Ok(Self { _job: job })
            } else {
                Err(io::Error::last_os_error())
            }
        }
    }
}

#[cfg(unix)]
#[expect(unsafe_code, reason = "signaux aux groupes de processus")]
mod process {
    use std::ffi::OsString;
    use std::io;

    use tokio::process::{Child, Command};

    pub fn prepare(command: &mut Command) {
        command.process_group(0);
        // SAFETY : `prctl` est sûr entre `fork` et `exec`.
        #[cfg(target_os = "linux")]
        unsafe {
            command.pre_exec(|| {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) == 0 {
                    Ok(())
                } else {
                    Err(io::Error::last_os_error())
                }
            });
        }
    }

    pub fn program(name: &str) -> OsString {
        name.into()
    }

    /// Groupe du serveur et de ses descendants.
    pub struct Tree(libc::pid_t);

    impl Tree {
        pub fn hold(child: &Child) -> io::Result<Self> {
            let id = child.id().ok_or(io::ErrorKind::NotFound)?;
            Ok(Self(id as libc::pid_t))
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            // SAFETY : aucun pointeur ; un groupe déjà vide rend une erreur ignorée.
            unsafe {
                libc::kill(-self.0, libc::SIGKILL);
            }
        }
    }
}
