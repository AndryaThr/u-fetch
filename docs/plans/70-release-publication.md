# 70 : Release et publication

> Construire et publier les installeurs par GitHub Actions, comme turbodl : release-please, workflows réutilisables, publication sur GitHub Releases et sur le VPS. Les installeurs eux-mêmes existent déjà en local (plan [24](24-packaging-local.md)).

**Phase :** P8 · **Dépend de :** [24](24-packaging-local.md), [34](34-cli-profils.md), [69](69-ci-github.md) · **Suite :** [71 Déploiement de la documentation](71-deploiement-docs.md), [72 Signature et canaux](72-signature-canaux.md)

## Workflows
| Workflow | Déclencheur | Rôle |
|---|---|---|
| `release.yml` | push sur `main` / manuel | **release-please** maintient la PR de version (numéro + CHANGELOG ; `release-please-config.json`, `.release-please-manifest.json`). À la publication : appelle `package.yml` (canal `stable`), `deploy-docs.yml` (plan 71), puis `deploy-web.yml` (plan 73) |
| `nightly.yml` | quotidien s'il y a des commits + manuel | Version `nightly` : `package.yml` (canal `nightly`) et `deploy-docs.yml` |
| `package.yml` | réutilisable | Matrice Windows / Linux, chaque job lance **`cargo xtask package`** puis ses tests d'installation ; archives du CLI (dont musl) ; image Docker ; sommes, signature minisign, SBOM ; publication |

## Publication
- **GitHub Releases** : tous les artefacts du plan 24, les archives du CLI (`ufetch-cli-<version>-windows-x64.zip`, `ufetch-cli-<version>-linux-x64-musl.tar.gz`), `SHA256SUMS`, `SHA256SUMS.minisig` (clé publique minisign publiée, comme `pub_key` dans turbodl), SBOM CycloneDX.
- **VPS** : `downloads/<version>/` + mise à jour de `downloads/versions.json` (lu par la page de téléchargement du site), une seule exécution à la fois (`concurrency`), comme l'action `publish-downloads` de turbodl.
- **Image Docker** du CLI : `ghcr.io/<org>/ufetch:<version>` (Alpine/musl et distroless).

## Détails
- Linux construit sur `ubuntu-22.04` (glibc ancienne).
- Secrets : `VPS_HOST`, `VPS_PORT`, `VPS_USER`, `VPS_KNOWN_HOSTS`, `VPS_PASSWORD` (mêmes noms et même action `.github/actions/vps-ssh` que turbodl), clé minisign.
- SemVer, une version pour l'app et le CLI ; le format de fichiers a sa propre version.
- Tests d'installation en CI : NSIS et MSI silencieux sur runner Windows, deb/rpm dans des conteneurs Debian, Ubuntu, Fedora.

> **À trancher avant la première publication :** sans signature Authenticode, SmartScreen avertit à l'installation (plan 72).

## Critères d'acceptation
- [ ] Chaque release produit tous les artefacts, avec sommes et signature, sur GitHub Releases et sur le VPS (`versions.json` à jour).
- [ ] Les artefacts publiés sont identiques à ceux de `cargo xtask package` pour le même commit (même structure, mêmes tests).
- [ ] Deux publications simultanées sont impossibles.
