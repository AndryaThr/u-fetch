//! `u-fetch-api` : `serve`, `admin set`, `backup`.

use std::io::IsTerminal;
use std::path::Path;
use std::process::ExitCode;

use u_fetch_api::config::Config;
use u_fetch_api::state::Site;
use u_fetch_api::{account, db, server};

const USAGE: &str = "\
Usage :
  u-fetch-api serve
  u-fetch-api admin set --email <adresse> [--no-second-factor]
  u-fetch-api backup <fichier>
Réglages (environnement) :
  UF_API_ORIGIN     origine publique, https://…
  UF_API_DATA       dossier des données
  UF_API_SECRET     32 caractères au hasard au moins
  UF_API_VERSIONS   chemin de downloads/versions.json
  UF_API_ADDR       127.0.0.1:8787 par défaut
  UF_API_MAX_MB     taille maximale de la base, 500 par défaut";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["serve"] => serve(),
        ["admin", "set", "--email", email] => set_admin(email, true),
        ["admin", "set", "--email", email, "--no-second-factor"] => set_admin(email, false),
        ["backup", file] => backup(Path::new(file)),
        #[cfg(debug_assertions)]
        ["dev"] => dev(),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run(site: u_fetch_api::state::Shared) -> Result<(), String> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(8)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?
        .block_on(server::serve(site))
}

fn serve() -> Result<(), String> {
    run(Site::open(Config::from_env()?)?)
}

/// Lit le mot de passe sans l'afficher, deux fois ; ou une ligne d'un tube.
fn password() -> Result<String, String> {
    if !std::io::stdin().is_terminal() {
        let mut line = String::new();
        std::io::stdin()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        return Ok(line.trim_end_matches(['\r', '\n']).to_owned());
    }
    let ask = |text: &str| rpassword::prompt_password(text).map_err(|e| e.to_string());
    let first = ask("Mot de passe : ")?;
    if ask("Encore une fois : ")? != first {
        return Err("les deux mots de passe diffèrent".into());
    }
    Ok(first)
}

fn set_admin(email: &str, second_factor: bool) -> Result<(), String> {
    let config = Config::from_env()?;
    let mut conn = db::open(&config.data)?;
    let password = password()?;
    account::check(email, &password)?;
    let transaction = conn.transaction().map_err(|e| e.to_string())?;
    let created = account::set(
        &transaction,
        &config.secret,
        email,
        &password,
        second_factor,
    )
    .map_err(|e| e.code.to_owned())?;
    transaction.commit().map_err(|e| e.to_string())?;
    println!("Compte enregistré ; les sessions ouvertes sont fermées.");
    if let Some(factor) = created {
        println!("\nSecond facteur, à ajouter à une application de codes :");
        println!("  clé : {}\n  lien : {}", factor.key, factor.uri);
        println!("\nCodes de secours, chacun employé une fois, à garder hors ligne :");
        for code in factor.recovery {
            println!("  {code}");
        }
    }
    Ok(())
}

fn backup(file: &Path) -> Result<(), String> {
    let conn = db::open(&Config::from_env()?.data)?;
    db::backup(&conn, file)
}

/// Serveur de développement : base remplie d'exemples et compte local.
#[cfg(debug_assertions)]
fn dev() -> Result<(), String> {
    use u_fetch_api::seed;
    let config = Config::from_env()?;
    let mut conn = db::open(&config.data)?;
    let empty: bool = conn
        .query_row("SELECT NOT EXISTS (SELECT 1 FROM admin)", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if empty {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |t| t.as_secs().cast_signed());
        let transaction = conn.transaction().map_err(|e| e.to_string())?;
        account::set(
            &transaction,
            &config.secret,
            seed::EMAIL,
            seed::PASSWORD,
            false,
        )
        .and_then(|_| seed::fill(&transaction, now, 300, 40_000))
        .map_err(|e| e.code.to_owned())?;
        transaction.commit().map_err(|e| e.to_string())?;
    }
    drop(conn);
    println!("compte local : {} / {}", seed::EMAIL, seed::PASSWORD);
    run(Site::open(config)?)
}
