---
summary: Escriba, pruebe y comparta un plugin en Rust. Parte de una plantilla, declara los accesos que el plugin necesita, compila un archivo WebAssembly y lo instala en u-fetch.
badge: desktop
next: plugins.md, cli/plugins.md, variables.md
---

# Escribir un plugin

Un plugin es una carpeta con dos archivos: `plugin.yaml`, que lo describe, y `plugin.wasm`, su código. Para usar plugins existentes, lea [Plugins](plugins.md).

:::prerequisites

- [Rust](https://rustup.rs) y su destino `wasm32-wasip2`;
- `cargo-generate`, que copia la plantilla;
- la aplicación de escritorio o el comando `ufetch`.

:::

## Elegir un tipo

| Tipo          | Lo que recibe el plugin                      | Lo que devuelve       |
| ------------- | -------------------------------------------- | --------------------- |
| `auth`        | La petición lista para enviar, y sus ajustes | La petición firmada   |
| `importer`    | El texto de un archivo                       | Peticiones y carpetas |
| `exporter`    | Las peticiones de una colección              | Un archivo            |
| `codegen`     | Una petición, con los secretos ocultos       | Código para pegar     |
| `template-fn` | Los argumentos de `{{fn:nombre …}}`          | Un texto              |

## De la plantilla a la primera llamada

:::steps

### Crear el proyecto

```sh
cargo install cargo-generate
rustup target add wasm32-wasip2
cargo generate --git https://github.com/AndryaThr/u-fetch crates/uf-plugin-sdk/template
```

La plantilla pide un nombre y un tipo, y escribe un plugin que ya funciona.

### Escribir la función

Cada tipo tiene un trait que implementar. Este añade una función a las variables:

```text title="src/lib.rs"
use uf_plugin_sdk::template_fn::{Guest, PluginError};

struct Upper;

impl Guest for Upper {
    fn name() -> String { "upper".into() }
    fn description() -> String { "Pone un texto en mayúsculas.".into() }
    fn evaluate(args: Vec<String>) -> Result<String, PluginError> {
        Ok(args.join(" ").to_uppercase())
    }
}

uf_plugin_sdk::export_template_fn!(Upper);
```

### Declarar el plugin

```yaml title="plugin.yaml"
id: upper # a-z, 0-9 y guiones, 64 caracteres como máximo
name: Mayúsculas
version: 0.1.0
kind: template-fn
permissions: []
```

### Compilarlo

```sh
cargo build --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/upper.wasm plugin.wasm
```

### Instalarlo y activarlo

```sh
ufetch plugins install .
ufetch plugins enable upper
```

En una petición, escriba `{{fn:upper hola}}`: el valor mostrado es `HOLA`.

:::

## Pedir accesos

Un plugin no ve nada del ordenador, salvo lo que `plugin.yaml` pide y el usuario concede. Pida solo lo que usa: la lista se muestra antes de la instalación.

| Permiso                   | Da                                                                                            |
| ------------------------- | --------------------------------------------------------------------------------------------- |
| `network:api.example.com` | Peticiones HTTP a este host. Se aceptan `*.example.com` y `api.example.com:8443`              |
| `files:cache`             | Lectura y escritura en una carpeta. Una ruta relativa parte de la carpeta de datos del plugin |
| `env:MI_TOKEN`            | La lectura de una variable de entorno                                                         |

La red pasa por `uf_plugin_sdk::http::send`; las demás conexiones siempre se rechazan, y no se siguen las redirecciones.

:::warning

Cada llamada parte de una instancia nueva: nada queda en memoria entre dos llamadas. Guarde lo que deba durar en una carpeta `files:`. Una llamada se detiene después de 30 segundos, o al superar 128 MiB de memoria.

:::

## Probar

- Devuelva `PluginError::InvalidInput` con un mensaje claro cuando falte un ajuste: u-fetch lo muestra al usuario.
- Reinstale después de cada compilación con `ufetch plugins install .`; los ajustes y la activación se conservan.
- Para un plugin `auth`, envíe una petición a un servidor que devuelva lo que recibe, y compruebe la firma.

## Distribuir

1. Aumente `version` en `plugin.yaml`.
2. Ponga `plugin.yaml` y `plugin.wasm` en un archivo ZIP.
3. Publique el archivo con su huella SHA-256, por ejemplo en las versiones de su repositorio.

La persona que lo instala elige **Instalar un archivo**, lee los accesos pedidos y acepta. Una versión nueva que añade un permiso vuelve a pedir ese acuerdo.

## Otro lenguaje

La interfaz se describe en [`ufetch-plugin.wit`](https://github.com/AndryaThr/u-fetch/blob/main/crates/uf-plugin-sdk/wit/ufetch-plugin.wit). Cualquier lenguaje capaz de compilar un componente WebAssembly puede usarla.
