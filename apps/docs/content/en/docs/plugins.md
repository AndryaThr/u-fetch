---
summary: Add an authentication, a format, a code generator or a function. A plugin runs isolated and reaches only what you granted.
badge: desktop
next: plugin-guide.md, cli/plugins.md, scripts.md
---

# Plugins

A plugin adds to u-fetch an authentication, an import or export format, a code generator or a function you can use in variables.

## Install

1. Open a collection, then the **Plugins** tool.
2. Click **Install an archive…** (a ZIP file) or **Install a folder…**.
3. Read the requested access, then click **Grant and install**.
4. Tick **Active in all collections** or **Active in this collection**.

The activation in a collection is written in its `ufetch.yaml` file and is shared with it. Each person must still install the plugin: a collection cannot install it for them.

In a terminal, use [`ufetch plugins`](cli/plugins.md).

## Use

- **Authentication**: in the **Auth** tab, choose **Plugin**, then the plugin. Its settings are written in JSON and can contain variables. The plugin sees the method, the address, the headers and the body, except a form with files or a body read from a file.
- **Import**: a file that u-fetch does not recognize is offered to the plugins active in all collections.
- **Export**: the format appears in the export list. The plugin receives the requests and their folders; what it does not receive (authentication, scripts, environments…) is listed after the export.
- **Code generation**: the generator appears in the **Code as…** list. Secrets are masked before they are passed to it.
- **Function**: write `{{fn:name argument}}` wherever a variable is accepted, for example `{{fn:upper hello}}`. Separate the arguments with spaces, put quotes around an argument that contains some, and write `$name` to pass the value of a variable: `{{fn:sign "GET /items" $apiKey}}`.

## Security

A plugin runs isolated from the rest of your computer. It can read a file or an environment variable, or contact a server, only if you granted it, and it is stopped if it computes for too long or asks for too much memory. An authentication plugin cannot send your request to another server without that consent.

It does receive the data it works on. With network access, it can send that data to the granted servers: only install plugins whose author you know.

The requests made by a plugin do not use the proxy or the certificates set in u-fetch.

## Write a plugin

A plugin is a WebAssembly component and a `plugin.yaml` file. The Rust SDK and its project template give a starting point for each kind:

```bash
cargo generate --git https://github.com/AndryaThr/u-fetch crates/uf-plugin-sdk/template
```

```yaml
id: signature
name: In-house signature
version: 1.0.0
kind: auth # auth, importer, exporter, codegen or template-fn
permissions:
  - network:auth.example.test
  - files:cache
  - env:SIGNATURE_KEY
```

`files:` gives read and write access to a folder. A relative path starts from the data folder of the plugin, deleted with it.
