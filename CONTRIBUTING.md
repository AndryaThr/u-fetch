# Contribuer à u-fetch

Merci de votre intérêt ! Ce document décrit l'environnement et les conventions du projet.

## Environnement

- **Rust** stable (voir `rust-toolchain.toml` ; la cible `wasm32-unknown-unknown` est installée automatiquement).
  - Sous **Windows**, utiliser la chaîne **MSVC** (`x86_64-pc-windows-msvc`) avec les _Build Tools_ de Visual Studio. Si votre chaîne par défaut est GNU : `rustup override set stable-x86_64-pc-windows-msvc` à la racine du dépôt.
  - Sous **Linux**, les paquets requis par Tauri 2 (WebKitGTK 4.1, etc.) : voir les [prérequis Tauri](https://v2.tauri.app/start/prerequisites/), et les en-têtes Kerberos pour l'authentification Negotiate (`libkrb5-dev` sous Debian et Ubuntu, `krb5-devel` sous Fedora).
- **Node ≥ 22** avec **Corepack** activé (`corepack enable`) : la version de Yarn est fixée par `package.json`.
- **wasi-sdk 35**, pour le cœur de la version web (son C : SQLite, QuickJS, libgit2) : décompresser [la version de votre plateforme](https://github.com/WebAssembly/wasi-sdk/releases) dans `target/wasi/sdk`, ou donner son dossier par `WASI_SDK_PATH`.
- **wasmtime 36**, pour rejouer les suites de scripts dans le cœur web (`cargo xtask web-core --test`) : les versions plus récentes n'ont plus les fils d'exécution WASI.
- **cargo-deny** : `cargo install cargo-deny --locked`.

## Vérification locale

Tout se vérifie en local avec `cargo xtask` :

| Commande               | Rôle                                                                                                                                                                                                                                                                                                     |
| ---------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `cargo xtask check`    | Format, clippy, tests Rust et TS, lint TS, portabilité wasm du cœur, licences et audits. **À passer avant chaque commit.**                                                                                                                                                                               |
| `cargo xtask gen`      | Régénère les types TypeScript depuis les types Rust (après toute modification d'une commande ou d'un type exposé à l'UI)                                                                                                                                                                                 |
| `cargo xtask e2e`      | Parité avec Newman, version web dans un navigateur sans fenêtre, application de bureau sans la montrer (sous Linux : `xvfb-run`, `WebKitWebDriver`, sans réseau), puis NTLM et Negotiate contre un domaine Samba en conteneur (Docker démarré). `--newman`, `--web` ou `--desktop` : cette partie seule. |
| `cargo xtask web-core` | Construit le cœur WASM de la version web, avant `yarn web:build` ou `yarn workspace @u-fetch/web dev`.                                                                                                                                                                                                   |
| `cargo xtask hooks`    | Installe les hooks git facultatifs (`pre-commit` : format, lint et corpus du scan de secrets ; `pre-push` : `check`)                                                                                                                                                                                     |

## Règles d'architecture

- Toute la logique métier vit dans `uf-core` ; l'app desktop n'expose que des commandes fines.
- L'UI (`packages/ui`) ne parle au cœur que par l'interface `Transport` et n'importe jamais `@tauri-apps/*` (un lint le vérifie).
- Les crates `uf-model`, `uf-store`, `uf-vars` et `uf-convert` doivent compiler en `wasm32-unknown-unknown` : pas d'accès direct au système de fichiers, au réseau ni à du code C.
- Pas de crate ni de module vide « pour plus tard ».

## Conventions

- Messages de commit au format [Conventional Commits](https://www.conventionalcommits.org/fr/) ; versions en SemVer (une version unique pour l'app et le CLI).
- Une PR qui ajoute une fonction contient ses tests, sa documentation utilisateur (en/fr/es) et les routes du backend de test qui servent à la tester.
- Rust : `cargo fmt`, `clippy -D warnings`. TypeScript : `oxlint` et Prettier.

## Certificat d'origine (DCO)

Chaque commit doit être signé (`git commit -s`), ce qui ajoute une ligne `Signed-off-by`. Vous certifiez ainsi le [Developer Certificate of Origin](https://developercertificate.org/) : vous avez le droit de soumettre cette contribution sous les licences du projet.

## Licence

En contribuant, vous acceptez que votre contribution soit distribuée sous la double licence MIT / Apache-2.0 du projet, sans condition supplémentaire.
