# 69 : Intégration continue (GitHub Actions)

**Phase** P8 · **Statut** écrit, jamais lancé · **Dépend de** 01 (`cargo xtask`), 05 · **Suite** 70 · Modèle : workflows de turbodl.

## But
Brancher sur GitHub Actions les contrôles locaux existants. **La CI n'invente aucun contrôle** : elle appelle les mêmes commandes `cargo xtask`.

## À construire (`.github/workflows/`)

### `test.yml` (manuel)
Matrice `windows-latest` + `ubuntu-22.04` (glibc ancienne) :
- `cargo xtask check` (avec `--locked` pour cargo ; installer cargo-deny, cargo-audit, cible wasm32, Node 22, corepack/yarn) ;
- `cargo xtask bench` sur runners stables, comparé à la référence de la branche principale (stocker `bench/baseline/<os>.json` de `main` comme artefact ou dans une branche dédiée) ; régression > 10 % ou budget dépassé → échec ; historique publié en artefact JSON puis page du site ;
- `cargo xtask e2e` : E2E desktop (WebdriverIO + `tauri-driver`), parcours hors ligne (namespace réseau Linux ou proxy journalisant), comparatif Newman vs `ufetch run`, conteneurs NTLM/Kerberos et HTTP/3 ;
- tests de génération de code (runtimes installés : Python, Node, Go, Java, .NET, PHP, Ruby…) ;
- recettes CI du plan 57 dans un dépôt d'exemple.

### `nightly.yml`
Manuel : `cargo xtask fuzz <durée longue>` ; builds non signés Windows et Linux en artefacts ; appellera `package.yml` et `deploy-docs.yml` (plans 70, 71).

### Pratiques
- Caches `Swatinem/rust-cache` et yarn.
- Licences : `cargo deny` refuse GPL/AGPL dans le binaire (déjà dans `deny.toml`).

## Critères d'acceptation
- [ ] `test.yml`, lancé sur une branche qui casse clippy, un test, la compilation WASM ou un budget de performance, échoue.
- [x] Les commandes lancées en CI sont exactement les commandes `cargo xtask` locales.
- [ ] Le nightly produit des builds Windows et Linux téléchargeables et un rapport de fuzzing.

## Piège
Le banc est bruité (plan 05) : runners dédiés ou seuils par mesure, sinon faux échecs.

## Décisions (26/12/2026)
Fichiers : `.github/workflows/test.yml`, `nightly.yml` et `.github/actions/setup`. Les critères non cochés demandent une vraie exécution sur GitHub.

- **Tout est manuel** (demande de l'utilisateur) : aucun workflow ne part sur un push, une demande de fusion ou à heure fixe. `package.yml` et `deploy-site.yml` ne sont appelés que par un workflow lancé à la main. En contrepartie, rien n'empêche de fusionner sans avoir lancé `test.yml`.
- **Banc** : la référence du dépôt vient d'un autre ordinateur. `test.yml` mesure donc la version donnée dans `base`, puis la branche choisie, à la suite, sur la même machine : la différence entre machines disparaît, et aucune référence n'est à stocker.
- **`cargo audit`** : non ajouté, `cargo deny` contrôle déjà les avis de sécurité dans `cargo xtask check`.
- **`nightly.yml`**, comme celui de TurboDL : publie une version d'essai de `main` et, si c'est coché, déploie le site ou le serveur (plans 70 et 71). Le fuzzing long est une case à part.
- **Recettes du plan 57** : pas rejouées par `test.yml`. Elles emploient `ufetch` publié (image ou archive), qui n'existe pas encore.
- **À régler sur GitHub** : voir [deploy/README.md](../../deploy/README.md).
