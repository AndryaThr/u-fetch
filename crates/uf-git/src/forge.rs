//! Liens vers la forge déduits de l'URL d'un dépôt distant (plan 37).
//!
//! Fonctions pures : aucune E/S, testables sur des URL HTTPS et SSH. Les hôtes
//! auto-hébergés sont reconnus à leur nom (`gitlab`, `gitea`, Codeberg) ; un
//! hôte inconnu ne produit aucun lien plutôt qu'un lien faux.

/// Forge reconnue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Forge {
    GitHub,
    GitLab,
    Gitea,
    Bitbucket,
    AzureDevOps,
}

/// Dépôt distant analysé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgeRemote {
    pub forge: Forge,
    /// URL web de la forge, sans slash final.
    pub base: String,
    /// Chemin du projet, séparé par des `/` (pour Azure : `org/projet/dépôt`).
    pub project: String,
}

impl ForgeRemote {
    fn segments(&self) -> Vec<&str> {
        self.project.split('/').collect()
    }

    /// Lien vers un commit (identifiant court ou complet).
    pub fn commit(&self, hash: &str) -> Option<String> {
        if !is_hash(hash) {
            return None;
        }
        Some(match self.forge {
            Forge::GitHub | Forge::Gitea => {
                format!("{}/{}/commit/{hash}", self.base, self.project)
            }
            Forge::GitLab => format!("{}/{}/-/commit/{hash}", self.base, self.project),
            Forge::Bitbucket => format!("{}/{}/commits/{hash}", self.base, self.project),
            Forge::AzureDevOps => {
                let [org, project, repo] = self.segments()[..] else {
                    return None;
                };
                format!(
                    "{base}/{org}/{project}/_git/{repo}/commit/{hash}",
                    base = self.base
                )
            }
        })
    }

    /// Lien vers une branche ou un tag.
    pub fn branch(&self, name: &str) -> Option<String> {
        if !is_ref(name) {
            return None;
        }
        Some(match self.forge {
            Forge::GitHub => format!("{}/{}/tree/{}", self.base, self.project, encode_path(name)),
            Forge::GitLab => format!(
                "{}/{}/-/tree/{}",
                self.base,
                self.project,
                encode_path(name)
            ),
            Forge::Gitea => format!(
                "{}/{}/src/branch/{}",
                self.base,
                self.project,
                encode_path(name)
            ),
            Forge::Bitbucket => {
                format!("{}/{}/src/{}/", self.base, self.project, encode_path(name))
            }
            Forge::AzureDevOps => {
                let [org, project, repo] = self.segments()[..] else {
                    return None;
                };
                format!(
                    "{base}/{org}/{project}/_git/{repo}?version=GB{}",
                    encode_component(name),
                    base = self.base
                )
            }
        })
    }

    /// Lien de comparaison `base` → `head`. Azure DevOps n'a pas de format
    /// stable reproduit ici : pas de lien.
    pub fn compare(&self, base: &str, head: &str) -> Option<String> {
        if !is_ref(base) || !is_ref(head) || self.forge == Forge::AzureDevOps {
            return None;
        }
        let base = encode_path(base);
        let head = encode_path(head);
        Some(match self.forge {
            Forge::GitHub | Forge::Gitea => {
                format!("{}/{}/compare/{base}...{head}", self.base, self.project)
            }
            Forge::GitLab => format!("{}/{}/-/compare/{base}...{head}", self.base, self.project),
            Forge::Bitbucket => format!(
                "{}/{}/branches/compare/{head}..{base}",
                self.base, self.project
            ),
            Forge::AzureDevOps => return None,
        })
    }
}

fn is_hash(hash: &str) -> bool {
    !hash.is_empty() && hash.len() <= 64 && hash.chars().all(|c| c.is_ascii_hexdigit())
}

fn is_ref(name: &str) -> bool {
    !name.is_empty() && !name.chars().any(char::is_control) && !name.starts_with('-')
}

fn encode_byte(byte: u8, out: &mut String, keep_slash: bool) {
    let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');
    if unreserved || (keep_slash && byte == b'/') {
        out.push(byte as char);
    } else {
        out.push_str(&format!("%{byte:02X}"));
    }
}

fn encode_path(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        encode_byte(byte, &mut out, true);
    }
    out
}

fn encode_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        encode_byte(byte, &mut out, false);
    }
    out
}

fn split_url(raw: &str) -> Option<(String, String, String, String)> {
    let raw = raw.trim().trim_end_matches('/');
    if raw.is_empty() {
        return None;
    }
    let (scheme, authority, path) = match raw.split_once("://") {
        Some((scheme, rest)) => {
            let (authority, path) = match rest.find('/') {
                Some(at) => (&rest[..at], &rest[at + 1..]),
                None => (rest, ""),
            };
            (scheme.to_ascii_lowercase(), authority, path)
        }
        None => {
            // Forme scp : git@hôte:chemin (pas de `://`).
            let (left, right) = raw.split_once(':')?;
            if left.contains('/') || left.contains('\\') {
                return None;
            }
            ("ssh".to_owned(), left, right)
        }
    };
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let (hostname, port) = match authority.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => {
            (host.to_ascii_lowercase(), Some(port.to_owned()))
        }
        _ => (authority.to_ascii_lowercase(), None),
    };
    if hostname.is_empty() {
        return None;
    }
    Some((scheme, hostname, port.unwrap_or_default(), path.to_owned()))
}

/// Analyse l'URL d'un dépôt distant. Renvoie `None` pour une forge inconnue.
pub fn remote(url: &str) -> Option<ForgeRemote> {
    let (scheme, host, port, path) = split_url(url)?;
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    if path.is_empty() {
        return None;
    }
    if host == "dev.azure.com" || host.ends_with(".visualstudio.com") || host == "ssh.dev.azure.com"
    {
        let project = azure_project(&host, path)?;
        return Some(ForgeRemote {
            forge: Forge::AzureDevOps,
            base: "https://dev.azure.com".to_owned(),
            project,
        });
    }
    let forge = if host == "github.com" || host.ends_with(".github.com") {
        Forge::GitHub
    } else if host.contains("gitlab") {
        Forge::GitLab
    } else if host.ends_with("bitbucket.org") {
        Forge::Bitbucket
    } else if host == "codeberg.org" || host.contains("gitea") {
        Forge::Gitea
    } else {
        return None;
    };
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let project = match forge {
        Forge::GitLab => parts.join("/"),
        _ if parts.len() >= 2 => format!("{}/{}", parts[0], parts[1]),
        _ => return None,
    };
    let web_port = if scheme == "http" || scheme == "https" {
        if port.is_empty() {
            String::new()
        } else {
            format!(":{port}")
        }
    } else {
        String::new()
    };
    Some(ForgeRemote {
        forge,
        base: format!("https://{host}{web_port}"),
        project,
    })
}

fn azure_project(host: &str, path: &str) -> Option<String> {
    let rest = path.strip_prefix("v3/").unwrap_or(path);
    let parts: Vec<&str> = rest.split('/').filter(|part| !part.is_empty()).collect();
    if path.starts_with("v3/") {
        return (parts.len() >= 3).then(|| format!("{}/{}/{}", parts[0], parts[1], parts[2]));
    }
    let at = parts.iter().position(|part| *part == "_git")?;
    let repo = parts.get(at + 1)?;
    if host.ends_with(".visualstudio.com") {
        let org = host.split('.').next()?;
        // `DefaultCollection` éventuel avant le projet.
        let project = parts.get(at.checked_sub(1)?)?;
        return Some(format!("{org}/{project}/{repo}"));
    }
    if host == "ssh.dev.azure.com" {
        return None;
    }
    let org = parts.first()?;
    let project = parts.get(at.checked_sub(1)?)?;
    Some(format!("{org}/{project}/{repo}"))
}

/// Lien vers un commit, à partir de l'URL du dépôt.
pub fn commit_url(remote_url: &str, hash: &str) -> Option<String> {
    remote(remote_url)?.commit(hash)
}

/// Lien vers une branche ou un tag.
pub fn branch_url(remote_url: &str, branch: &str) -> Option<String> {
    remote(remote_url)?.branch(branch)
}

/// Lien de comparaison entre deux références.
pub fn compare_url(remote_url: &str, base: &str, head: &str) -> Option<String> {
    remote(remote_url)?.compare(base, head)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_https_et_ssh() {
        for url in [
            "https://github.com/owner/repo.git",
            "git@github.com:owner/repo.git",
            "ssh://git@github.com/owner/repo.git",
            "https://github.com/owner/repo",
        ] {
            let parsed = remote(url).unwrap();
            assert_eq!(parsed.forge, Forge::GitHub);
            assert_eq!(parsed.project, "owner/repo");
            assert_eq!(
                commit_url(url, "abc123").as_deref(),
                Some("https://github.com/owner/repo/commit/abc123")
            );
            assert_eq!(
                branch_url(url, "feat/x y").as_deref(),
                Some("https://github.com/owner/repo/tree/feat/x%20y")
            );
            assert_eq!(
                compare_url(url, "main", "feat/x").as_deref(),
                Some("https://github.com/owner/repo/compare/main...feat/x")
            );
        }
        assert!(commit_url("https://github.com/owner/repo", "zz").is_none());
        assert!(commit_url("https://github.com/owner/repo", "").is_none());
    }

    #[test]
    fn gitlab_sous_groupes_et_auto_herberge() {
        let parsed = remote("git@gitlab.example.test:grp/sous/projet.git").unwrap();
        assert_eq!(parsed.forge, Forge::GitLab);
        assert_eq!(parsed.project, "grp/sous/projet");
        assert_eq!(
            parsed.commit("deadbeef").as_deref(),
            Some("https://gitlab.example.test/grp/sous/projet/-/commit/deadbeef")
        );
        assert_eq!(
            parsed.branch("main").as_deref(),
            Some("https://gitlab.example.test/grp/sous/projet/-/tree/main")
        );
        assert_eq!(
            parsed.compare("main", "dev").as_deref(),
            Some("https://gitlab.example.test/grp/sous/projet/-/compare/main...dev")
        );
    }

    #[test]
    fn gitea_et_codeberg() {
        let parsed = remote("https://gitea.example.test/owner/repo.git").unwrap();
        assert_eq!(parsed.forge, Forge::Gitea);
        assert_eq!(
            parsed.branch("main").as_deref(),
            Some("https://gitea.example.test/owner/repo/src/branch/main")
        );
        let codeberg = remote("https://codeberg.org/owner/repo").unwrap();
        assert_eq!(codeberg.forge, Forge::Gitea);
        assert_eq!(
            codeberg.commit("0123abc").as_deref(),
            Some("https://codeberg.org/owner/repo/commit/0123abc")
        );
    }

    #[test]
    fn bitbucket_https_et_ssh() {
        for url in [
            "https://bitbucket.org/workspace/repo.git",
            "git@bitbucket.org:workspace/repo.git",
        ] {
            let parsed = remote(url).unwrap();
            assert_eq!(parsed.forge, Forge::Bitbucket);
            assert_eq!(
                parsed.commit("abc").as_deref(),
                Some("https://bitbucket.org/workspace/repo/commits/abc")
            );
            assert_eq!(
                parsed.branch("main").as_deref(),
                Some("https://bitbucket.org/workspace/repo/src/main/")
            );
            assert_eq!(
                parsed.compare("main", "dev").as_deref(),
                Some("https://bitbucket.org/workspace/repo/branches/compare/dev..main")
            );
        }
    }

    #[test]
    fn azure_devops_https_ssh_et_visualstudio() {
        let https = remote("https://org@dev.azure.com/org/projet/_git/repo").unwrap();
        assert_eq!(https.forge, Forge::AzureDevOps);
        assert_eq!(https.project, "org/projet/repo");
        assert_eq!(
            https.commit("abc123").as_deref(),
            Some("https://dev.azure.com/org/projet/_git/repo/commit/abc123")
        );
        assert_eq!(
            https.branch("main").as_deref(),
            Some("https://dev.azure.com/org/projet/_git/repo?version=GBmain")
        );
        assert_eq!(https.compare("main", "dev"), None);

        let ssh = remote("git@ssh.dev.azure.com:v3/org/projet/repo").unwrap();
        assert_eq!(ssh.project, "org/projet/repo");
        assert_eq!(
            ssh.commit("abc").as_deref(),
            Some("https://dev.azure.com/org/projet/_git/repo/commit/abc")
        );

        let legacy = remote("https://org.visualstudio.com/projet/_git/repo").unwrap();
        assert_eq!(legacy.project, "org/projet/repo");
    }

    #[test]
    fn hote_inconnu_ou_url_invalide() {
        assert!(remote("https://example.test/owner/repo.git").is_none());
        assert!(remote("").is_none());
        assert!(remote("n'importe quoi").is_none());
        let parsed = remote("https://gitea.example.test:8443/owner/repo").unwrap();
        assert_eq!(parsed.base, "https://gitea.example.test:8443");
    }
}
