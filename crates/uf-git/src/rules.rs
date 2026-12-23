//! Règles de détection de secrets (plan 38).
//!
//! Inspirées de la liste de [gitleaks](https://github.com/gitleaks/gitleaks)
//! (licence MIT, © 2019 Zach Rice et contributeurs), réécrites pour la crate
//! `regex` (pas de lookaround ni de rétroréférences). Chaque `description` est
//! une clé Fluent (`locales/*/scan.ftl`). Quand un motif a un groupe 1, il
//! désigne la valeur secrète (sinon la correspondance entière).

/// Une règle : identifiant stable, motif et clé de description traduite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub id: &'static str,
    pub pattern: &'static str,
    pub description: &'static str,
}

impl Rule {
    const fn new(id: &'static str, pattern: &'static str, description: &'static str) -> Self {
        Self {
            id,
            pattern,
            description,
        }
    }
}

/// Règles explicites, essayées dans cet ordre (les plus spécifiques d'abord).
pub static RULES: &[Rule] = &[
    Rule::new(
        "aws-access-key-id",
        r"\b(?:AKIA|ASIA|ABIA|ACCA|AIDA|AROA|AIPA|ANPA|ANVA)[0-9A-Z]{16}\b",
        "scan-rule-aws-access-key-id",
    ),
    Rule::new(
        "aws-secret-access-key",
        r#"(?i)(?:aws[_-]?secret[_-]?access[_-]?key|aws[_-]?secret[_-]?key|secret[_-]?access[_-]?key)\s*[:=]\s*["']?([A-Za-z0-9/+=]{40})["']?"#,
        "scan-rule-aws-secret-access-key",
    ),
    Rule::new(
        "github-pat",
        r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{36,255}\b",
        "scan-rule-github-pat",
    ),
    Rule::new(
        "github-fine-grained-pat",
        r"\bgithub_pat_[A-Za-z0-9_]{22,255}\b",
        "scan-rule-github-fine-grained-pat",
    ),
    Rule::new(
        "gitlab-pat",
        r"\bglpat-[A-Za-z0-9_-]{20,255}\b",
        "scan-rule-gitlab-pat",
    ),
    Rule::new(
        "slack-token",
        r"\bxox[abprs]-[A-Za-z0-9-]{10,255}\b",
        "scan-rule-slack-token",
    ),
    Rule::new(
        "slack-app-token",
        r"\bxapp-[0-9]-[A-Za-z0-9-]{10,255}\b",
        "scan-rule-slack-app-token",
    ),
    Rule::new(
        "stripe-secret-key",
        r"\b(?:sk|rk)_live_[A-Za-z0-9]{16,247}\b",
        "scan-rule-stripe-secret-key",
    ),
    Rule::new(
        "google-api-key",
        r"\bAIza[0-9A-Za-z_-]{35}\b",
        "scan-rule-google-api-key",
    ),
    Rule::new(
        "jwt",
        r"\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b",
        "scan-rule-jwt",
    ),
    Rule::new(
        "private-key",
        r"(?s)-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY-----.*?-----END (?:[A-Z0-9 ]+ )?PRIVATE KEY-----",
        "scan-rule-private-key",
    ),
    Rule::new(
        "npm-token",
        r"\bnpm_[A-Za-z0-9]{36}\b",
        "scan-rule-npm-token",
    ),
    Rule::new(
        "pypi-token",
        r"\bpypi-[A-Za-z0-9_-]{50,}\b",
        "scan-rule-pypi-token",
    ),
    Rule::new(
        "sendgrid-api-key",
        r"\bSG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{16,}\b",
        "scan-rule-sendgrid-api-key",
    ),
    Rule::new(
        "digitalocean-token",
        r"\bdop_v1_[a-f0-9]{64}\b",
        "scan-rule-digitalocean-token",
    ),
    Rule::new(
        "huggingface-token",
        r"\bhf_[A-Za-z0-9]{30,}\b",
        "scan-rule-huggingface-token",
    ),
    Rule::new(
        "anthropic-api-key",
        r"\bsk-ant-[A-Za-z0-9_-]{20,}\b",
        "scan-rule-anthropic-api-key",
    ),
    Rule::new(
        "openai-api-key",
        r"\bsk-(?:proj-|svcacct-)?[A-Za-z0-9_-]{20,}\b",
        "scan-rule-openai-api-key",
    ),
    Rule::new(
        "vault-token",
        r"\bhvs\.[A-Za-z0-9_-]{20,}\b",
        "scan-rule-vault-token",
    ),
    Rule::new(
        "telegram-bot-token",
        r"\b[0-9]{8,10}:AA[A-Za-z0-9_-]{30,}\b",
        "scan-rule-telegram-bot-token",
    ),
    Rule::new(
        "postman-api-key",
        r"\bPMAK-[A-Za-z0-9]{24,}\b",
        "scan-rule-postman-api-key",
    ),
    Rule::new(
        "url-password",
        r"[a-zA-Z][a-zA-Z0-9+.-]*://[^\s/:@]+:([^\s/@]{4,})@",
        "scan-rule-url-password",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_unique_and_descriptions_are_fluent_keys() {
        let mut ids: Vec<&str> = RULES.iter().map(|rule| rule.id).collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "identifiants de règle dupliqués");
        for rule in RULES {
            assert!(rule.description.starts_with("scan-rule-"), "{}", rule.id);
        }
    }
}
