# uf-plugin-sdk

SDK Rust des plugins WebAssembly d'**u-fetch**. Un plugin est un composant
`wasm32-wasip2` qui exporte le monde WIT de son type :

| `kind`        | Trait à implémenter                 | Macro d'export        |
| ------------- | ----------------------------------- | --------------------- |
| `auth`        | `uf_plugin_sdk::auth::Guest`        | `export_auth!`        |
| `importer`    | `uf_plugin_sdk::importer::Guest`    | `export_importer!`    |
| `exporter`    | `uf_plugin_sdk::exporter::Guest`    | `export_exporter!`    |
| `codegen`     | `uf_plugin_sdk::codegen::Guest`     | `export_codegen!`     |
| `template-fn` | `uf_plugin_sdk::template_fn::Guest` | `export_template_fn!` |

L'interface complète est dans [`wit/ufetch-plugin.wit`](wit/ufetch-plugin.wit). Un
autre langage qui sait écrire un composant WebAssembly peut s'en servir directement.

## Commencer

```sh
cargo install cargo-generate
cargo generate --git https://github.com/AndryaThr/u-fetch crates/uf-plugin-sdk/template
rustup target add wasm32-wasip2
cargo build --release --target wasm32-wasip2
```

Copiez le composant (`target/wasm32-wasip2/release/<nom>.wasm`) en `plugin.wasm` à
côté de `plugin.yaml`, puis installez le dossier, ou son archive ZIP :

```sh
ufetch plugins install .
```

## Manifeste

```yaml
id: mon-plugin # a-z, 0-9 et tirets, 64 caractères au plus
name: Mon plugin
version: 0.1.0
kind: auth
permissions:
  - network:api.exemple.test # ou *.exemple.test, api.exemple.test:8443
  - files:cache # relatif : dans le dossier de données du plugin
  - env:MON_JETON
```

L'utilisateur accorde ces permissions à l'installation ; sans elles, le plugin est
refusé.

## Bac à sable

La bibliothèque standard fonctionne, mais tout ce qui n'est pas accordé échoue :

- les fichiers sous les chemins `files:` seulement, en lecture et en écriture ;
- `std::env::var` ne voit que les variables `env:` ;
- le réseau passe par `uf_plugin_sdk::http::send`, vers les hôtes `network:`. Les
  redirections ne sont pas suivies, et les sockets sont toujours refusées ;
- un plugin `auth` ne peut envoyer la requête vers un autre serveur que si cet hôte
  est accordé.

Chaque appel part d'une instance neuve (rien ne reste en mémoire entre deux appels),
avec environ 2 milliards d'instructions, 128 Mio de mémoire et 30 secondes.

Des exemples complets sont dans `examples/plugins/`.
