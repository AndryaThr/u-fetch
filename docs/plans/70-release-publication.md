# 70 : Release et publication

**Phase** P8 · **Statut** écrit, jamais lancé · **Dépend de** 24, 34, 69 · **Suite** 71, 72 · Modèle : turbodl.

## But
Construire et publier les installeurs par GitHub Actions (release-please, workflows réutilisables), sur GitHub Releases et le VPS. Les installeurs existent déjà en local (`cargo xtask package`, plan 24).

## Workflows (`.github/workflows/`)
| Workflow | Déclencheur | Rôle |
|---|---|---|
| `release.yml` | push sur `main` / manuel | release-please maintient la PR de version (numéro + CHANGELOG ; `release-please-config.json`, `.release-please-manifest.json`). À la publication : `package.yml` (canal `stable`), `deploy-docs.yml` (71), `deploy-web.yml` (73) |
| `nightly.yml` | quotidien si commits + manuel | version `nightly` : `package.yml` (canal `nightly`) et `deploy-docs.yml` |
| `package.yml` | réutilisable (`workflow_call`) | matrice Windows / Linux : `cargo xtask package --test` ; archives du CLI (dont musl) ; image Docker ; `SHA256SUMS`, signature minisign, SBOM CycloneDX (`cargo cyclonedx` + npm) ; publication |

## Publication
- GitHub Releases : artefacts du plan 24, archives du CLI (`ufetch-cli-<version>-windows-x64.zip`, `ufetch-cli-<version>-linux-x64-musl.tar.gz`), `SHA256SUMS`, `SHA256SUMS.minisig` (clé publique minisign publiée, comme `pub_key` dans turbodl), SBOM.
- VPS : `downloads/<version>/` + mise à jour de `downloads/versions.json` (page de téléchargement, plan 25) ; `concurrency` (une publication à la fois), comme l'action `publish-downloads` de turbodl.
- Image Docker du CLI : `ghcr.io/<org>/ufetch:<version>` (Alpine/musl et distroless).
- Secrets : `VPS_HOST`, `VPS_PORT`, `VPS_USER`, `VPS_KNOWN_HOSTS`, `VPS_PASSWORD` (mêmes noms et action `.github/actions/vps-ssh` que turbodl), clé minisign.
- Linux construit sur `ubuntu-22.04`. Tests d'installation : NSIS et MSI silencieux sur runner Windows, deb/rpm dans conteneurs Debian, Ubuntu, Fedora.
- SemVer : une version pour l'app et le CLI ; le format a sa propre version.

## À trancher avant la première publication
Sans signature Authenticode, SmartScreen avertit à l'installation (plan 72).

## Critères d'acceptation
- [ ] Chaque release produit tous les artefacts, avec sommes et signature, sur GitHub Releases et sur le VPS (`versions.json` à jour).
- [ ] Les artefacts publiés sont identiques à ceux de `cargo xtask package` pour le même commit (même structure, mêmes tests).
- [ ] Deux publications simultanées sont impossibles.

## Décisions (26/12/2026)
Fichiers : `release.yml`, `package.yml`, `release-please-config.json`, `apps/docs/scripts/versions.mjs` (essayé), `deploy/test-install.sh` et `deploy/test-upgrade.ps1`. Aucun critère n'est coché : tous demandent GitHub, le VPS ou une clé.

- **Lancement à la main seulement**, comme turbodl : un `push` sur `main` ne publie jamais rien.
- **Clé SSH dédiée**, pas de mot de passe : la question du plan 71 est tranchée. Secret `VPS_SSH_KEY` à la place de `VPS_PASSWORD` ; l'empreinte du serveur est obligatoire.
- **Canal `nightly`** : non publié. Un MSI n'accepte pas de numéro `0.2.0-nightly`, et la page de téléchargement ne doit proposer que des versions essayées.
- **Ordre** : tout est construit, installé et mis à jour depuis la version précédente avant la première écriture vers l'extérieur ; `versions.json` est écrit en dernier.
- **SBOM** : un seul fichier CycloneDX pour Rust et npm, tiré des fichiers de verrou.
- **Version web** : `cargo xtask package` écrit aussi `u-fetch-web-<version>.zip`, sous Windows seulement ; elle ne dépend pas du système.
- **Image du CLI** : l'interface qu'elle embarque vient de ce zip, donc de ce qui a été essayé.
