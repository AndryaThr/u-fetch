# 01 : Socle du monorepo

**Phase** P0 · **Statut** fait (Linux à vérifier) · **Dépend de** —

## But
Squelette du dépôt : workspace Cargo, app Tauri vide, UI partagée, frontières transport et portabilité, `cargo xtask`.

## Ce qui existe
- Workspace Cargo (resolver 3, édition 2024) : `Cargo.toml` racine, membres `crates/*`, `apps/desktop/src-tauri`, `bench`, `xtask`. Dépendances partagées dans `[workspace.dependencies]`. Lints du workspace : `unsafe_code = deny`, clippy `all = warn`.
- `rust-toolchain.toml` (stable + cible `wasm32-unknown-unknown`), `.cargo/config.toml` (alias `xtask`), `deny.toml`.
- Yarn 4 (corepack, `nodeLinker: node-modules`), workspaces `packages/*` et `apps/desktop`. Scripts racine : `tauri`, `lint` (oxlint + prettier), `format`, `typecheck`, `test`.
- `packages/ui` : React 19, Vite 8, TypeScript 7 (SolidJS 1.9 jusqu'au plan 77). `Transport` (`src/transport.ts`) = seule interface UI ↔ cœur. `bindings.ts` généré.
- `apps/desktop` : Tauri 2.13. `src-tauri/src/lib.rs` : commandes `app_info`, `ui_ready` (imprime `UF_UI_READY` si `UF_BENCH` est défini), `builder()`, `bindings()`, `run()`. Types TS générés par tauri-specta (`=2.0.0-rc.30`, specta `=2.0.0-rc.29`, specta-typescript 0.0.16) ; test `src-tauri/tests/bindings.rs` vérifie qu'ils sont à jour. Feature `spike` (jamais livrée) et `custom-protocol`.
- `tauri.conf.json` : CSP `connect-src ipc: http://ipc.localhost uf: http://uf.localhost`, bundle inactif, icônes provisoires. `capabilities/default.json` minimal.
- `.oxlintrc.json` : `no-restricted-imports` avec `regex: "^@tauri-apps/"` (l'UI n'importe jamais Tauri).
- `xtask/src/main.rs` : `check` (lane Rust et lane TS en parallèle, puis traductions), `gen`, `bench`, `fuzz`, `hooks` (pre-commit : fmt + lint ; pre-push : check + bench).
- Licences MIT/Apache, `CONTRIBUTING.md` (DCO), `README.md`, `.editorconfig`, `.gitattributes` (LF).

## Pour étendre
- Nouvelle crate : dossier `crates/uf-xxx`, entrée dans `[workspace.dependencies]`, `[lints] workspace = true`. Si portable, l'ajouter à la liste wasm32 de `xtask/src/main.rs`.
- Nouveau contrôle : ajouter une étape à la lane Rust ou TS dans `xtask/src/main.rs` (la lane s'arrête à la première erreur).
- Commandes prévues par d'autres plans : `cargo xtask e2e` (NTLM et Negotiate faits au plan 28 ; app desktop au plan 65), `package` (24), `icons` et `screenshots` (08).

## Pièges
- Windows : toolchain MSVC obligatoire (GNU ne compile pas Tauri).
- Pas de `crate-type` cdylib/staticlib sur `uf-desktop` (collision de PDB).
- Pas d'attribut `#[specta::specta]` sur les commandes : tauri-specta suffit.

## Critères d'acceptation
- [x] `yarn install && yarn tauri dev` lance l'application vide sous Windows et sous Linux. *(Windows vérifié ; Linux à vérifier.)*
- [x] Une commande Rust appelée depuis l'UI passe par l'interface de transport, avec des types TS générés.
- [x] Les crates portables compilent pour `wasm32-unknown-unknown`.
- [x] `cargo xtask check` passe sous Windows et sous Linux, et échoue sur une erreur clippy, un test cassé ou une dépendance non portable dans une crate portable. *(Windows vérifié, y compris les trois échecs ; Linux à vérifier.)*
- [x] Licence, CONTRIBUTING et conventions sont en place.
