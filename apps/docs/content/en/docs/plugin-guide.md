---
summary: Write, test and share a plugin in Rust. You start from a template, declare the access the plugin needs, build a WebAssembly file, then install it in u-fetch.
badge: desktop
next: plugins.md, cli/plugins.md, variables.md
---

# Write a plugin

A plugin is a folder with two files: `plugin.yaml`, which describes it, and `plugin.wasm`, its code. To use existing plugins, read [Plugins](plugins.md).

:::prerequisites

- [Rust](https://rustup.rs) and its `wasm32-wasip2` target;
- `cargo-generate`, which copies the template;
- the desktop app or the `ufetch` command.

:::

## Choose a kind

| Kind          | What the plugin receives                       | What it gives back   |
| ------------- | ---------------------------------------------- | -------------------- |
| `auth`        | The request ready to be sent, and its settings | The signed request   |
| `importer`    | The text of a file                             | Requests and folders |
| `exporter`    | The requests of a collection                   | A file               |
| `codegen`     | A request, secrets masked                      | Code to paste        |
| `template-fn` | The arguments of `{{fn:name …}}`               | A text               |

## From the template to the first call

:::steps

### Create the project

```sh
cargo install cargo-generate
rustup target add wasm32-wasip2
cargo generate --git https://github.com/AndryaThr/u-fetch crates/uf-plugin-sdk/template
```

The template asks for a name and a kind, then writes a plugin that already works.

### Write the function

Each kind has one trait to implement. This one adds a function to variables:

```text title="src/lib.rs"
use uf_plugin_sdk::template_fn::{Guest, PluginError};

struct Upper;

impl Guest for Upper {
    fn name() -> String { "upper".into() }
    fn description() -> String { "Upper-cases a text.".into() }
    fn evaluate(args: Vec<String>) -> Result<String, PluginError> {
        Ok(args.join(" ").to_uppercase())
    }
}

uf_plugin_sdk::export_template_fn!(Upper);
```

### Declare the plugin

```yaml title="plugin.yaml"
id: upper # a-z, 0-9 and hyphens, 64 characters at most
name: Upper case
version: 0.1.0
kind: template-fn
permissions: []
```

### Build it

```sh
cargo build --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/upper.wasm plugin.wasm
```

### Install and activate it

```sh
ufetch plugins install .
ufetch plugins enable upper
```

In a request, write `{{fn:upper hello}}`: the value shown is `HELLO`.

:::

## Ask for access

A plugin sees nothing of the computer unless `plugin.yaml` asks for it and the user agrees. Ask only for what you use: the list is shown before the installation.

| Permission                | Gives                                                                                      |
| ------------------------- | ------------------------------------------------------------------------------------------ |
| `network:api.example.com` | HTTP requests to this host. `*.example.com` and `api.example.com:8443` are accepted        |
| `files:cache`             | Reading and writing in a folder. A relative path starts from the data folder of the plugin |
| `env:MY_TOKEN`            | Reading one environment variable                                                           |

The network goes through `uf_plugin_sdk::http::send`; other connections are always refused, and redirects are not followed.

:::warning

Each call starts from a new instance: nothing stays in memory between two calls. Keep what must last in a `files:` folder. A call is stopped after 30 seconds, or beyond 128 MiB of memory.

:::

## Test

- Return `PluginError::InvalidInput` with a clear message when a setting is missing: u-fetch shows it to the user.
- Reinstall after each build with `ufetch plugins install .`; the settings and the activation are kept.
- For an `auth` plugin, send a request to a server that returns what it receives, and check the signature.

## Distribute

1. Raise `version` in `plugin.yaml`.
2. Put `plugin.yaml` and `plugin.wasm` in a ZIP archive.
3. Publish the archive with its SHA-256 checksum, for instance in the releases of your repository.

The person who installs it chooses **Install an archive**, reads the requested access, then accepts. Adding a permission in a new version asks for that agreement again.

## Another language

The interface is described in [`ufetch-plugin.wit`](https://github.com/AndryaThr/u-fetch/blob/main/crates/uf-plugin-sdk/wit/ufetch-plugin.wit). Any language that can build a WebAssembly component can use it.
