// Pas de console en plus de la fenêtre sous Windows, en release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    let words: Vec<_> = std::env::args_os().collect();
    // Lancé par git ou ssh pour poser une question (plan 85) : aucune fenêtre.
    if let Some(code) = uf_app::git_helper(&words) {
        return code;
    }
    uf_desktop::run();
    std::process::ExitCode::SUCCESS
}
