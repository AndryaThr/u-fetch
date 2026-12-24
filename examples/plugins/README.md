# Plugins d'exemple

Un plugin par type, compilé en `wasm32-wasip2` et exercé par les tests
(`crates/uf-plugin/tests/examples.rs`, `crates/uf-core/tests/plugins.rs`).

| Dossier         | Type          | Ce qu'il fait                                           |
| --------------- | ------------- | ------------------------------------------------------- |
| `auth-demo`     | `auth`        | ajoute un en-tête `X-Signature` calculé avec une clé    |
| `importer-demo` | `importer`    | lit le format texte `UFETCH-DEMO 1`                     |
| `exporter-demo` | `exporter`    | écrit ce même format                                    |
| `codegen-demo`  | `codegen`     | générateur `example-http`                               |
| `template-demo` | `template-fn` | `{{fn:upper texte}}`                                    |
| `sandbox-probe` | `template-fn` | tente chaque accès au monde extérieur (tests de l'hôte) |

Ce dossier est un workspace Cargo séparé.

```sh
rustup target add wasm32-wasip2
cargo build --release --target wasm32-wasip2 --manifest-path examples/plugins/Cargo.toml
```

Un plugin installable est un dossier (ou son archive ZIP) qui contient `plugin.yaml`
et le composant, renommé `plugin.wasm`. Le guide complet est dans
`apps/docs/content/fr/docs/plugins.md`.
