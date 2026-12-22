//! `ufetch` lancé pour de vrai, dans une copie portable : la liste, les
//! paramètres et les profils de l'utilisateur ne sont ni lus ni modifiés.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub struct Cli {
    dir: tempfile::TempDir,
}

impl Cli {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        std::fs::create_dir(&app).unwrap();
        std::fs::write(app.join("portable"), "").unwrap();
        let exe = Path::new(env!("CARGO_BIN_EXE_ufetch"));
        let copy = app.join(exe.file_name().unwrap());
        if std::fs::hard_link(exe, &copy).is_err() {
            std::fs::copy(exe, &copy).unwrap();
        }
        std::fs::create_dir(dir.path().join("work")).unwrap();
        Self { dir }
    }

    /// Dossier courant des commandes.
    pub fn work(&self) -> PathBuf {
        self.dir.path().join("work")
    }

    pub fn data(&self) -> PathBuf {
        self.dir.path().join("app").join("data")
    }

    pub fn write(&self, path: &str, text: &str) -> PathBuf {
        let path = self.work().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    pub fn read(&self, path: &str) -> String {
        let path = self.work().join(path);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} : {e}", path.display()))
    }

    pub fn command(&self, args: &[&str]) -> Command {
        let exe = Path::new(env!("CARGO_BIN_EXE_ufetch")).file_name().unwrap();
        let mut command = Command::new(self.dir.path().join("app").join(exe));
        command.current_dir(self.work()).args(args);
        for (name, _) in std::env::vars() {
            if name.starts_with("UFETCH_") {
                command.env_remove(name);
            }
        }
        command.env("UFETCH_LANG", "en");
        command
    }

    pub fn run(&self, args: &[&str]) -> Ran {
        Ran::from(self.command(args).output().unwrap())
    }
}

#[derive(Debug)]
pub struct Ran {
    pub code: i32,
    pub out: String,
    pub err: String,
}

impl From<Output> for Ran {
    fn from(output: Output) -> Self {
        Self {
            code: output.status.code().unwrap_or(-1),
            out: String::from_utf8(output.stdout).unwrap(),
            err: String::from_utf8(output.stderr).unwrap(),
        }
    }
}

impl Ran {
    #[track_caller]
    pub fn expect(self, code: i32) -> Self {
        assert_eq!(self.code, code, "{self:#?}");
        self
    }

    #[track_caller]
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.out).unwrap_or_else(|e| panic!("{e} : {self:#?}"))
    }
}
