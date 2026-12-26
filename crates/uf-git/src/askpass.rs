//! Questions de git et de SSH (plan 85) : passphrase, compte, empreinte d'un serveur.
//!
//! git et ssh lancent le programme nommé par `GIT_ASKPASS` et `SSH_ASKPASS` avec la
//! question en argument. Ce programme est u-fetch lui-même ([`helper`]) : il la porte
//! à l'application par une connexion locale, avec un jeton qui ne vaut que pour cette
//! commande git, et écrit la réponse à git. La réponse n'est ni gardée ni journalisée.
//!
//! Hors d'[`interactive`], toute question est refusée aussitôt : rien n'attend en silence.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum QuestionKind {
    /// Serveur SSH jamais vu : son empreinte est à vérifier.
    HostKey,
    /// Passphrase d'une clé.
    Passphrase,
    Username,
    Password,
    /// Autorisation à donner, sans texte.
    Confirm,
    /// Code à usage unique ou question d'un serveur : le texte dit tout.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Question {
    pub kind: QuestionKind,
    /// Dossier du dépôt, ou adresse clonée.
    pub repository: String,
    /// Clé, compte ou serveur concerné.
    pub subject: String,
    /// Type et empreinte de la clé du serveur.
    pub fingerprint: Option<String>,
    /// Texte de git ou de SSH.
    pub text: String,
    /// La réponse précédente a été refusée.
    pub again: bool,
    /// Un agent SSH tourne : la clé peut y être chargée.
    pub agent: bool,
}

/// Réponse de l'utilisateur. Sans `Debug` : elle ne s'écrit nulle part.
#[allow(missing_debug_implementations)]
pub struct Answer {
    pub text: String,
    /// Charger la clé dans l'agent SSH.
    pub keep: bool,
}

/// Pose une question ; `None` annule l'opération. Le second argument dit si git attend
/// toujours la réponse.
pub type Asker = Arc<dyn Fn(&Question, &dyn Fn() -> bool) -> Option<Answer> + Send + Sync>;

#[derive(Clone)]
struct Session {
    ask: Asker,
    cancelled: Arc<AtomicBool>,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

/// Exécute `work` ; les commandes git de ce fil y posent leurs questions à `ask`.
pub fn interactive<T>(ask: Asker, work: impl FnOnce() -> T) -> T {
    struct Restore(Option<Session>);
    impl Drop for Restore {
        fn drop(&mut self) {
            SESSION.set(self.0.take());
        }
    }
    let session = Session {
        ask,
        cancelled: Arc::default(),
    };
    let _restore = Restore(SESSION.replace(Some(session)));
    work()
}

/// L'utilisateur a annulé une question de l'opération en cours.
pub(crate) fn cancelled() -> bool {
    SESSION.with_borrow(|session| {
        session
            .as_ref()
            .is_some_and(|session| session.cancelled.load(Ordering::Relaxed))
    })
}

/// Lit une question de git ou de SSH, en anglais (`LC_ALL=C`).
fn parse(text: &str, repository: &str) -> Question {
    let quoted = |text: &str| {
        let start = text.find(['\'', '"'])?;
        let mark = text[start..].chars().next()?;
        let end = text.rfind(mark)?;
        (end > start).then(|| text[start + 1..end].to_owned())
    };
    let mut fingerprint = None;
    let (kind, subject) = if text.contains("(yes/no") {
        fingerprint = text.lines().find_map(|line| {
            let (name, print) = line.split_once(" key fingerprint is ")?;
            Some(format!("{name} {}", print.trim_end_matches('.')))
        });
        let host = text
            .split_once("host '")
            .and_then(|(_, rest)| rest.split_once("' can't"))
            .map(|(host, _)| host.to_owned());
        (QuestionKind::HostKey, host)
    } else if text.to_ascii_lowercase().contains("passphrase for") {
        (QuestionKind::Passphrase, quoted(text))
    } else if text.starts_with("Username for") {
        (QuestionKind::Username, quoted(text))
    } else if text.starts_with("Password for") {
        (QuestionKind::Password, quoted(text))
    } else if let Some((account, _)) = text.split_once("'s password") {
        (QuestionKind::Password, Some(account.to_owned()))
    } else {
        (QuestionKind::Other, None)
    };
    Question {
        kind,
        repository: repository.to_owned(),
        subject: subject.unwrap_or_default(),
        fingerprint,
        text: text.trim().to_owned(),
        again: false,
        agent: false,
    }
}

#[cfg(not(any(target_os = "wasi", feature = "builtin")))]
pub(crate) use local::{Desk, kill_tree};
#[cfg(not(any(target_os = "wasi", feature = "builtin")))]
pub use local::{helper, set_helper};

/// Le moteur intégré ne lance aucun programme : il ne pose pas de question.
#[cfg(all(not(target_os = "wasi"), feature = "builtin"))]
pub fn set_helper(_: std::path::PathBuf) {}
#[cfg(all(not(target_os = "wasi"), feature = "builtin"))]
pub fn helper(_: &[std::ffi::OsString]) -> Option<std::process::ExitCode> {
    None
}

#[cfg(not(any(target_os = "wasi", feature = "builtin")))]
mod local {
    use std::ffi::OsString;
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, ExitCode};
    use std::sync::atomic::AtomicU32;
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    use super::*;

    const ADDRESS: &str = "U_FETCH_ASKPASS";
    const TOKEN: &str = "U_FETCH_ASKPASS_TOKEN";
    /// Adresse qui n'en est pas une : la question est refusée sans rien joindre.
    const REFUSE: &str = "refuse";
    /// Une question de SSH tient en quelques lignes.
    const MAX_TEXT: u64 = 16 << 10;
    /// Premier octet d'une réponse.
    const YES: u8 = b'+';

    static HELPER: OnceLock<PathBuf> = OnceLock::new();

    /// Programme que git et ssh lancent pour leurs questions.
    pub fn set_helper(path: PathBuf) {
        let _ = HELPER.set(path);
    }

    /// À appeler en premier par chaque programme u-fetch, avec ses arguments : si git ou
    /// ssh l'a lancé pour une question, la porte à l'application et rend le code de
    /// sortie. Un crochet git qui lance `ufetch` garde sa commande.
    pub fn helper(words: &[OsString]) -> Option<ExitCode> {
        let question = match words {
            [_, one] => one.to_string_lossy(),
            _ => "".into(),
        };
        let address = std::env::var(ADDRESS).ok();
        let Some(address) = address.filter(|_| question.trim().contains(' ')) else {
            if let Ok(exe) = std::env::current_exe() {
                set_helper(exe);
            }
            return None;
        };
        // Simple avis de SSH (« touchez votre clé ») : il n'attend aucune réponse.
        if std::env::var("SSH_ASKPASS_PROMPT").is_ok_and(|kind| kind == "none") {
            return Some(ExitCode::SUCCESS);
        }
        let answer = carry(&address, &question);
        let written = answer.is_some_and(|answer| {
            let mut out = std::io::stdout();
            out.write_all(&answer).and_then(|()| out.flush()).is_ok()
        });
        Some(if written {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        })
    }

    fn carry(address: &str, question: &str) -> Option<Vec<u8>> {
        let address: SocketAddr = address.parse().ok()?;
        let token = std::env::var(TOKEN).ok()?;
        let mut stream = TcpStream::connect(address).ok()?;
        stream
            .write_all(format!("{token}\n{question}").as_bytes())
            .ok()?;
        stream.shutdown(Shutdown::Write).ok()?;
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).ok()?;
        (answer.first() == Some(&YES)).then(|| answer.split_off(1))
    }

    /// Répond aux questions d'une commande git ; se ferme avec elle.
    pub(crate) struct Desk {
        open: Option<Open>,
    }

    struct Open {
        address: SocketAddr,
        token: String,
        shared: Arc<Shared>,
    }

    #[derive(Default)]
    struct Shared {
        closed: AtomicBool,
        /// Commande git, à arrêter si l'utilisateur annule.
        process: AtomicU32,
    }

    impl Desk {
        /// `repository` : ce que l'utilisateur reconnaît.
        pub(crate) fn open(dir: &Path, repository: String) -> Self {
            let session = SESSION.with_borrow(Clone::clone);
            Self {
                open: session.and_then(|session| Self::listen(dir, repository, session)),
            }
        }

        fn listen(dir: &Path, repository: String, session: Session) -> Option<Open> {
            HELPER.get()?;
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
            let address = listener.local_addr().ok()?;
            let mut bytes = [0u8; 32];
            getrandom::getrandom(&mut bytes).ok()?;
            let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            let shared = Arc::<Shared>::default();
            let work = Work {
                dir: dir.to_owned(),
                repository,
                token: token.clone(),
                session,
                shared: shared.clone(),
                seen: Mutex::default(),
            };
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    if work.shared.closed.load(Ordering::Relaxed) {
                        return;
                    }
                    let _ = work.serve(stream);
                }
            });
            Some(Open {
                address,
                token,
                shared,
            })
        }

        /// Prépare une commande : ses questions viennent ici, ou sont refusées.
        pub(crate) fn dress(&self, command: &mut Command) {
            // Sans programme à lancer, ssh ne doit pas attendre un terminal absent.
            let Some(helper) = HELPER.get() else {
                command.env("SSH_ASKPASS_REQUIRE", "never");
                return;
            };
            // Le ssh de Git pour Windows lit mal les barres inverses.
            let helper = if cfg!(windows) {
                helper.to_string_lossy().replace('\\', "/").into()
            } else {
                helper.clone().into_os_string()
            };
            command
                .env("GIT_ASKPASS", &helper)
                .env("SSH_ASKPASS", &helper)
                .env("SSH_ASKPASS_REQUIRE", "force");
            if std::env::var_os("DISPLAY").is_none() {
                // Un ssh d'avant 2020 n'appelle personne sans écran.
                command.env("DISPLAY", ":0");
            }
            match &self.open {
                Some(open) => {
                    command
                        .env(ADDRESS, open.address.to_string())
                        .env(TOKEN, &open.token);
                    #[cfg(unix)]
                    std::os::unix::process::CommandExt::process_group(command, 0);
                }
                None => {
                    // Le gestionnaire de Git pour Windows ouvrirait sa propre fenêtre.
                    command
                        .env(ADDRESS, REFUSE)
                        .env_remove(TOKEN)
                        .env("GCM_INTERACTIVE", "never");
                }
            }
        }

        pub(crate) fn started(&self, child: &Child) {
            if let Some(open) = &self.open {
                open.shared.process.store(child.id(), Ordering::Relaxed);
            }
        }
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            if let Some(open) = &self.open {
                open.shared.closed.store(true, Ordering::Relaxed);
                // Réveille le fil qui attend une connexion.
                let _ = TcpStream::connect(open.address);
            }
        }
    }

    struct Work {
        dir: PathBuf,
        repository: String,
        token: String,
        session: Session,
        shared: Arc<Shared>,
        /// Questions déjà posées : la même, encore, dit que la réponse était fausse.
        seen: Mutex<Vec<String>>,
    }

    impl Work {
        fn serve(&self, mut stream: TcpStream) -> std::io::Result<()> {
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            let mut text = String::new();
            (&stream).take(MAX_TEXT).read_to_string(&mut text)?;
            let Some((token, text)) = text.split_once('\n') else {
                return Ok(());
            };
            if !same(token, &self.token) || self.session.cancelled.load(Ordering::Relaxed) {
                return Ok(());
            }
            match self.answer(text) {
                Some(answer) => {
                    stream.write_all(&[YES])?;
                    stream.write_all(answer.as_bytes())?;
                    stream.write_all(b"\n")
                }
                None => {
                    self.session.cancelled.store(true, Ordering::Relaxed);
                    kill_tree(self.shared.process.load(Ordering::Relaxed));
                    Ok(())
                }
            }
        }

        fn answer(&self, text: &str) -> Option<String> {
            let mut question = parse(text, &self.repository);
            {
                let mut seen = self.seen.lock().expect("verrou");
                question.again = seen.iter().any(|earlier| earlier == text);
                seen.push(text.to_owned());
            }
            question.agent = question.kind == QuestionKind::Passphrase
                && matches!(ssh_add(&self.dir, "-l", None), Some(0 | 1));
            let wanted = || !self.shared.closed.load(Ordering::Relaxed);
            let Answer { text, keep } = (self.session.ask)(&question, &wanted)?;
            if keep && question.agent {
                // Une passphrase fausse ne charge rien ; ssh la redemandera.
                ssh_add(&self.dir, &question.subject, Some(&text));
            }
            Some(text)
        }
    }

    /// Comparaison en temps constant.
    fn same(a: &str, b: &str) -> bool {
        a.len() == b.len()
            && a.bytes()
                .zip(b.bytes())
                .fold(0, |all, (a, b)| all | (a ^ b))
                == 0
    }

    /// Lance le `ssh-add` qui va avec le `ssh` de git. 2 : aucun agent.
    fn ssh_add(dir: &Path, argument: &str, passphrase: Option<&str>) -> Option<i32> {
        let configured = std::env::var("GIT_SSH_COMMAND")
            .ok()
            .or_else(|| crate::run(dir, &["config", "--get", "core.sshCommand"]).ok())
            .or_else(|| std::env::var("GIT_SSH").ok())
            .unwrap_or_default();
        let desk = match passphrase {
            None => Desk { open: None },
            Some(text) => {
                let (text, first) = (text.to_owned(), AtomicBool::new(true));
                let ask: Asker = Arc::new(move |_, _| {
                    first.swap(false, Ordering::Relaxed).then(|| Answer {
                        text: text.clone(),
                        keep: false,
                    })
                });
                let session = Session {
                    ask,
                    cancelled: Arc::default(),
                };
                Desk {
                    open: Desk::listen(dir, String::new(), session),
                }
            }
        };
        // Par un alias, `ssh-add` se cherche là où git cherche `ssh`.
        let alias = format!("alias.uf-ssh-add=!{}", ssh_add_name(&configured));
        let mut command = crate::cli::git(dir);
        desk.dress(&mut command);
        let mut child = command
            .args(["-c", &alias, "uf-ssh-add", argument])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        desk.started(&child);
        child.wait().ok()?.code()
    }

    /// `ssh-add` placé à côté du programme de `core.sshCommand`, s'il nomme un chemin.
    fn ssh_add_name(configured: &str) -> String {
        let text = configured.trim();
        let program = match text.chars().next() {
            Some(mark @ ('"' | '\'')) => text[1..].split(mark).next(),
            _ => text.split_whitespace().next(),
        }
        .unwrap_or_default()
        .replace('\\', "/");
        match program.rsplit_once('/') {
            Some((folder, _)) => format!("'{}/ssh-add'", folder.replace('\'', r"'\''")),
            None => "ssh-add".into(),
        }
    }

    /// Arrête une commande git et ce qu'elle a lancé (ssh, ce programme).
    pub(crate) fn kill_tree(process: u32) {
        if process == 0 {
            return;
        }
        #[cfg(windows)]
        let mut command = {
            use std::os::windows::process::CommandExt;
            let mut command = Command::new("taskkill");
            command
                .args(["/T", "/F", "/PID", &process.to_string()])
                .creation_flags(0x0800_0000);
            command
        };
        #[cfg(not(windows))]
        let mut command = {
            let mut command = Command::new("kill");
            command.args(["-KILL", "--", &format!("-{process}")]);
            command
        };
        let _ = command.output();
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn ssh_add_is_the_one_of_ssh() {
            assert_eq!(ssh_add_name(""), "ssh-add");
            assert_eq!(ssh_add_name("ssh -v"), "ssh-add");
            assert_eq!(
                ssh_add_name(r#""C:\Windows\System32\OpenSSH\ssh.exe" -v"#),
                "'C:/Windows/System32/OpenSSH/ssh-add'"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_are_recognized() {
        let of = |text: &str| {
            let question = parse(text, "shop");
            (question.kind, question.subject, question.fingerprint)
        };
        assert_eq!(
            of("Enter passphrase for key '/home/it's/.ssh/id_ed25519': "),
            (
                QuestionKind::Passphrase,
                "/home/it's/.ssh/id_ed25519".into(),
                None
            )
        );
        assert_eq!(
            of("Username for 'https://git.test': "),
            (QuestionKind::Username, "https://git.test".into(), None)
        );
        assert_eq!(
            of("Password for 'https://ada@git.test': "),
            (QuestionKind::Password, "https://ada@git.test".into(), None)
        );
        assert_eq!(
            of("git@git.test's password: "),
            (QuestionKind::Password, "git@git.test".into(), None)
        );
        assert_eq!(
            of(
                "The authenticity of host 'git.test (10.0.0.1)' can't be established.\n\
                ED25519 key fingerprint is SHA256:abc.\n\
                This key is not known by any other names.\n\
                Are you sure you want to continue connecting (yes/no/[fingerprint])? "
            ),
            (
                QuestionKind::HostKey,
                "git.test (10.0.0.1)".into(),
                Some("ED25519 SHA256:abc".into())
            )
        );
        assert_eq!(of("Verification code: ").0, QuestionKind::Other);
    }
}
