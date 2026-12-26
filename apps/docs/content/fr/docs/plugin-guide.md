---
summary: Écrivez, essayez et partagez un plugin en Rust. Vous partez d’un modèle, déclarez les accès dont le plugin a besoin, construisez un fichier WebAssembly, puis l’installez dans u-fetch.
badge: desktop
next: plugins.md, cli/plugins.md, variables.md
---

# Écrire un plugin

Un plugin est un dossier de deux fichiers : `plugin.yaml`, qui le décrit, et `plugin.wasm`, son code. Pour vous servir de plugins existants, lisez [Plugins](plugins.md).

:::prerequisites

- [Rust](https://rustup.rs) et sa cible `wasm32-wasip2` ;
- `cargo-generate`, qui copie le modèle ;
- l’application de bureau ou la commande `ufetch`.

:::

## Choisir un type

| Type          | Ce que le plugin reçoit                    | Ce qu’il rend                |
| ------------- | ------------------------------------------ | ---------------------------- |
| `auth`        | La requête prête à partir, et ses réglages | La requête signée            |
| `importer`    | Le texte d’un fichier                      | Des requêtes et des dossiers |
| `exporter`    | Les requêtes d’une collection              | Un fichier                   |
| `codegen`     | Une requête, secrets masqués               | Du code à coller             |
| `template-fn` | Les arguments de `{{fn:nom …}}`            | Un texte                     |

## Du modèle au premier appel

:::steps

### Créer le projet

```sh
cargo install cargo-generate
rustup target add wasm32-wasip2
cargo generate --git https://github.com/AndryaThr/u-fetch crates/uf-plugin-sdk/template
```

Le modèle demande un nom et un type, puis écrit un plugin qui fonctionne déjà.

### Écrire la fonction

Chaque type a un trait à implémenter. Celui-ci ajoute une fonction aux variables :

```text title="src/lib.rs"
use uf_plugin_sdk::template_fn::{Guest, PluginError};

struct Upper;

impl Guest for Upper {
    fn name() -> String { "upper".into() }
    fn description() -> String { "Met un texte en majuscules.".into() }
    fn evaluate(args: Vec<String>) -> Result<String, PluginError> {
        Ok(args.join(" ").to_uppercase())
    }
}

uf_plugin_sdk::export_template_fn!(Upper);
```

### Déclarer le plugin

```yaml title="plugin.yaml"
id: upper # a-z, 0-9 et tirets, 64 caractères au plus
name: Majuscules
version: 0.1.0
kind: template-fn
permissions: []
```

### Le construire

```sh
cargo build --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/upper.wasm plugin.wasm
```

### L’installer et l’activer

```sh
ufetch plugins install .
ufetch plugins enable upper
```

Dans une requête, écrivez `{{fn:upper bonjour}}` : la valeur affichée est `BONJOUR`.

:::

## Demander des accès

Un plugin ne voit rien de l’ordinateur, sauf ce que `plugin.yaml` demande et que l’utilisateur accorde. Demandez seulement ce qui sert : la liste s’affiche avant l’installation.

| Permission                | Donne                                                                                            |
| ------------------------- | ------------------------------------------------------------------------------------------------ |
| `network:api.example.com` | Des requêtes HTTP vers cet hôte. `*.example.com` et `api.example.com:8443` sont acceptés         |
| `files:cache`             | La lecture et l’écriture dans un dossier. Un chemin relatif part du dossier de données du plugin |
| `env:MON_JETON`           | La lecture d’une variable d’environnement                                                        |

Le réseau passe par `uf_plugin_sdk::http::send` ; les autres connexions sont toujours refusées, et les redirections ne sont pas suivies.

:::warning

Chaque appel part d’une instance neuve : rien ne reste en mémoire entre deux appels. Gardez ce qui doit durer dans un dossier `files:`. Un appel est arrêté après 30 secondes, ou au-delà de 128 Mio de mémoire.

:::

## Essayer

- Rendez `PluginError::InvalidInput` avec un message clair quand un réglage manque : u-fetch le montre à l’utilisateur.
- Réinstallez après chaque construction avec `ufetch plugins install .` ; les réglages et l’activation sont gardés.
- Pour un plugin `auth`, envoyez une requête à un serveur qui renvoie ce qu’il reçoit, et vérifiez la signature.

## Distribuer

1. Augmentez `version` dans `plugin.yaml`.
2. Mettez `plugin.yaml` et `plugin.wasm` dans une archive ZIP.
3. Publiez l’archive avec son empreinte SHA-256, par exemple dans les versions de votre dépôt.

La personne qui l’installe choisit **Installer une archive**, lit les accès demandés, puis accepte. Une nouvelle version qui ajoute une permission redemande cet accord.

## Un autre langage

L’interface est décrite dans [`ufetch-plugin.wit`](https://github.com/AndryaThr/u-fetch/blob/main/crates/uf-plugin-sdk/wit/ufetch-plugin.wit). Tout langage qui sait construire un composant WebAssembly peut s’en servir.
