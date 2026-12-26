//! Envoi d'un feedback au serveur du site (plan 80). Rien ne part avant [`send`], que
//! seul le bouton « Envoyer » appelle ; un échec ne programme aucun nouvel essai.

use sha2::{Digest, Sha256};
use uf_exec::{HttpEngine, RequestBody};
use uf_git::scan::{Finding, ScanFile, scan};
use uf_model::CoreError;
use uf_model::feedback::{
    FeedbackChallenge, FeedbackDraft, FeedbackPost, FeedbackReceipt, FeedbackSource,
    FeedbackTechnical, MIN_FILL_MS, proof_holds,
};

use crate::essential::ESSENTIAL;

/// Site public, dont le serveur reçoit les feedbacks.
pub const SITE: &str = "https://u-fetch.herilanto.com";

/// Origine du serveur, ou rien si cette installation cache le feedback :
/// `UF_FEEDBACK=off`, ou l'adresse d'un autre serveur. La page web pose cette variable
/// d'après sa balise `u-fetch-feedback`, et envoie sinon à sa propre origine.
fn server() -> Option<String> {
    let page = || url::Url::parse(&std::env::var("UF_ORIGIN").ok()?).ok();
    match std::env::var("UF_FEEDBACK").ok().as_deref().map(str::trim) {
        Some("off") => None,
        Some(other) if !other.is_empty() => Some(other.trim_end_matches('/').to_owned()),
        _ if ESSENTIAL => Some(page()?.origin().ascii_serialization()),
        _ => Some(SITE.to_owned()),
    }
}

/// Ce que la case « informations techniques » joindrait, mot pour mot ; rien si le
/// feedback est caché.
pub fn technical(language: &str) -> Option<FeedbackTechnical> {
    server()?;
    let system = std::env::var("UF_SYSTEM").ok().filter(|_| ESSENTIAL);
    Some(FeedbackTechnical {
        version: crate::app_info().version,
        system: system
            .unwrap_or_else(|| format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)),
        language: language.to_owned(),
    })
}

/// Textes qui ressemblent à un secret, à montrer avant l'envoi. `path` nomme le champ.
pub fn check(draft: &FeedbackDraft) -> Vec<Finding> {
    let fields = [
        ("title", &draft.title),
        ("message", &draft.message),
        ("steps", &draft.steps),
        ("expected", &draft.expected),
        ("actual", &draft.actual),
    ];
    scan(&fields.map(|(name, text)| ScanFile::new(name, text.as_str())))
}

/// Réponse du serveur, ou l'erreur à montrer.
fn call(
    engine: &HttpEngine,
    method: &str,
    url: &str,
    body: Option<Vec<u8>>,
) -> Result<Vec<u8>, CoreError> {
    let unreachable = || CoreError::new("feedback-unreachable");
    let mut request = crate::send::plain(method, url)?;
    request.settings.follow_redirects = Some(false);
    if let Some(body) = body {
        request
            .headers
            .push(uf_exec::Header::new("Content-Type", "application/json"));
        request.body = RequestBody::Bytes(body);
    }
    let exchange = crate::send::wait(engine, request).map_err(|_| unreachable())?;
    let status = exchange.meta.status;
    if (200..300).contains(&status) {
        return Ok(exchange.body);
    }
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Refusal {
        error: String,
        retry_after: Option<u32>,
    }
    // Sans ce corps, ce n'est pas le serveur attendu : un portail, une autre page.
    let refusal: Refusal = serde_json::from_slice(&exchange.body).map_err(|_| unreachable())?;
    Err(match refusal.error.as_str() {
        "too-many" => CoreError::new("feedback-wait")
            .arg("minutes", refusal.retry_after.unwrap_or(60).div_ceil(60)),
        "already-received" => CoreError::new("feedback-already-received"),
        "email" => CoreError::new("feedback-email"),
        _ if status >= 500 => unreachable(),
        other => CoreError::new("feedback-refused").arg("reason", other.to_owned()),
    })
}

/// Petit calcul demandé par le serveur : sans effet pour une personne, coûteux pour un
/// robot qui envoie en masse.
fn solve(challenge: &str) -> u32 {
    let base = Sha256::new_with_prefix(format!("{challenge}."));
    (0..u32::MAX)
        .find(|answer| {
            let digest = base.clone().chain_update(answer.to_string()).finalize();
            proof_holds(&digest)
        })
        .unwrap_or_default()
}

pub fn send(
    engine: &HttpEngine,
    draft: FeedbackDraft,
    elapsed: u64,
) -> Result<FeedbackReceipt, CoreError> {
    let server = server().ok_or_else(|| CoreError::new("feedback-unreachable"))?;
    send_to(engine, &server, draft, elapsed)
}

/// [`send`], vers un serveur donné.
pub fn send_to(
    engine: &HttpEngine,
    server: &str,
    draft: FeedbackDraft,
    elapsed: u64,
) -> Result<FeedbackReceipt, CoreError> {
    // Un brouillon repris peut repartir aussitôt : attendre, plutôt que d'être pris pour
    // un robot.
    let missing = MIN_FILL_MS.saturating_sub(elapsed);
    std::thread::sleep(std::time::Duration::from_millis(missing));
    let elapsed = elapsed + missing;
    let read = |_| CoreError::new("feedback-unreachable");
    let url = format!("{server}/api/feedback");
    let given = call(engine, "GET", &format!("{url}/challenge"), None)?;
    let FeedbackChallenge { challenge } = serde_json::from_slice(&given).map_err(read)?;
    let post = FeedbackPost {
        draft,
        source: if ESSENTIAL {
            FeedbackSource::Web
        } else {
            FeedbackSource::Desktop
        },
        answer: solve(&challenge),
        challenge,
        elapsed,
        website: String::new(),
    };
    let body = serde_json::to_vec(&post).map_err(read)?;
    serde_json::from_slice(&call(engine, "POST", &url, Some(body))?).map_err(read)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uf_model::feedback::FeedbackKind;

    fn draft(message: &str) -> FeedbackDraft {
        FeedbackDraft {
            kind: FeedbackKind::Remark,
            title: "Un titre".into(),
            message: message.into(),
            steps: String::new(),
            expected: String::new(),
            actual: String::new(),
            email: String::new(),
            technical: None,
        }
    }

    #[test]
    fn a_secret_is_found_in_the_field_that_holds_it() {
        assert!(check(&draft("Le bouton ne répond pas")).is_empty());
        let found = check(&draft(&format!("mon jeton : ghp_{}", "a1B2".repeat(9))));
        assert_eq!(found[0].path, "message");
        assert_eq!(found[0].rule, "github-pat");
    }

    #[test]
    fn the_answer_satisfies_the_server() {
        let answer = solve("1.2.3");
        assert!(proof_holds(&Sha256::digest(format!("1.2.3.{answer}"))));
    }
}
