# 01 : Socle du monorepo

> Le squelette du dépôt sur lequel tout le reste se construit : organisation des dossiers, application Tauri vide, workspace Cargo, interface partagée, conventions.

**Phase :** P0 · **Dépend de :** — · **Référence :** [architecture](74-reference-architecture.md)

## Périmètre

### Organisation du dépôt
```
crates/            Cœur Rust (uf-model, uf-store, uf-vars, uf-exec, uf-convert, uf-db, uf-core au départ)
packages/ui/       Interface SolidJS, partagée par le desktop et la version web
apps/desktop/      Tauri 2 (src-tauri/ : commandes fines au-dessus d'uf-core), embarque packages/ui
apps/cli/          Binaire `ufetch` (plan 34)
apps/docs/         Site de documentation (plan 25)
apps/web/          Version web (plans 66 à 68)
locales/           Traductions Fluent en/fr/es (plan 06)
tests/server/      Backend de test Node.js (plan 04)
tests/corpus/      Exports réels d'autres outils (plan 22)
bench/             Banc de performance (plan 05)
assets/            Sources SVG du logo, des icônes, des illustrations et des images d'installeur (plan 08)
xtask/             Commandes de vérification et de build locales (§ Vérification locale)
docs/plans/        Ces plans
.github/workflows/ CI et publication (plans 69 à 73, en fin de projet)
```
On démarre avec les seules crates `model`, `store`, `vars`, `exec`, `convert`, `db` et `core`. Les autres sont créées quand leur code arrive : pas de crate vide « pour plus tard ».

### Application vide
- Tauri 2 + SolidJS + TypeScript + Vite. Une fenêtre qui affiche l'UI de `packages/ui` et appelle une commande `uf-core` de test.
- **Types TypeScript générés depuis Rust** (`specta` ou `ts-rs`), pour qu'aucune dérive ne soit possible entre l'IPC et l'UI.

### Deux frontières posées dès le départ (préparation de la version web)
- **Transport UI ↔ cœur :** l'UI ne parle au cœur que par une interface de transport unique, implémentée ici par l'IPC Tauri. Plus tard viendront un Worker WASM et l'agent local (plans 66 et 67). L'UI n'importe jamais Tauri directement.
- **Cœur portable ↔ plateforme :** `uf-model`, `uf-store` (au-dessus d'une interface de stockage), `uf-vars`, `uf-convert`, `uf-runner` et la logique sémantique git doivent compiler en `wasm32-unknown-unknown`. Système de fichiers, libcurl, git natif, SQLite natif et trousseau restent derrière la frontière de plateforme. Le contrôle fait partie de `cargo xtask check`.

### Vérification locale (`cargo xtask`)
L'implémentation se fait **d'abord en local** : tout contrôle que les plans décrivent « en CI » est une commande `cargo xtask` qui tourne sur le poste du développeur, sous Windows comme sous Linux. GitHub Actions n'arrive qu'en fin de projet (plan [69](69-ci-github.md)) et se contente d'appeler ces mêmes commandes.

| Commande | Contenu |
|---|---|
| `cargo xtask check` | `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test`, tests UI (Vitest) et lint TS, `cargo check --target wasm32-unknown-unknown` des crates portables, `cargo-deny` (licences, avis de sécurité), audit npm. Chaque plan y ajoute ses contrôles : tests du backend de test (04), clés de traduction (06), schémas générés à jour, `docs_sync` du CLI (34), build du site (25)… |
| `cargo xtask bench` | Banc de performance comparé à la référence (plan 05) |
| `cargo xtask fuzz` | Campagne de fuzzing des parseurs, durée réglable |
| `cargo xtask e2e` | Tests E2E de l'app (WebdriverIO + `tauri-driver`) et parcours hors ligne |
| `cargo xtask package` | Installeurs et archives pour la plateforme courante (plan 24) |
|| `cargo xtask icons` | Génère les icônes et images (ICO, PNG, BMP, favicon, PWA) depuis les sources SVG (plan 08) |
| `cargo xtask screenshots` | Captures d'écran du site, dans les trois langues, en clair et en sombre (plan 08) |
| `cargo xtask hooks` || Installe les hooks git facultatifs : `pre-commit` (format, lint, scan de secrets), `pre-push` (`check` + `bench`) |

`xtask` est un binaire Rust du workspace : aucun outil supplémentaire à installer en dehors de Rust, Node et yarn.

### Conventions
- Double licence **MIT / Apache-2.0**, contributions sous DCO (`Signed-off-by`), `CONTRIBUTING.md`.
- Conventional Commits, SemVer (une version unique pour l'app et le CLI ; le format de fichiers a sa propre version).
- Une PR qui ajoute une fonction contient ses tests, sa documentation utilisateur (plan 25) et les routes du backend de test qui servent à la tester (plan 04).
- `cargo fmt`, `clippy -D warnings`, `oxlint` et Prettier côté TS.

## Critères d'acceptation
- [x] `yarn install && yarn tauri dev` lance l'application vide sous Windows et sous Linux. *(Windows vérifié ; Linux à vérifier.)*
- [x] Une commande Rust appelée depuis l'UI passe par l'interface de transport, avec des types TS générés.
- [x] Les crates portables compilent pour `wasm32-unknown-unknown`.
- [x] `cargo xtask check` passe sous Windows et sous Linux, et échoue sur une erreur clippy, un test cassé ou une dépendance non portable dans une crate portable. *(Windows vérifié, y compris les trois échecs ; Linux à vérifier.)*
- [x] Licence, CONTRIBUTING et conventions sont en place.
