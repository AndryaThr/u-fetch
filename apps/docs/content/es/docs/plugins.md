---
summary: Añada una autenticación, un formato, un generador de código o una función. Un plugin se ejecuta aislado y solo alcanza lo que usted concedió.
badge: desktop
next: plugin-guide.md, cli/plugins.md, scripts.md
---

# Plugins

Un plugin añade a u-fetch una autenticación, un formato de importación o exportación, un generador de código o una función utilizable en las variables.

## Instalar

1. Abra una colección y después la herramienta **Plugins**.
2. Haga clic en **Instalar un archivo…** (un archivo ZIP) o en **Instalar una carpeta…**.
3. Lea los accesos pedidos y haga clic en **Conceder e instalar**.
4. Marque **Activo en todas las colecciones** o **Activo en esta colección**.

La activación en una colección se escribe en su archivo `ufetch.yaml` y se comparte con ella. Aun así, cada persona debe instalar el plugin: una colección no puede instalarlo por ella.

En un terminal, use [`ufetch plugins`](cli/plugins.md).

## Usar

- **Autenticación**: en la pestaña **Auth**, elija **Plugin** y después el plugin. Sus ajustes se escriben en JSON y pueden contener variables. El plugin ve el método, la dirección, las cabeceras y el cuerpo, salvo un formulario con archivos o un cuerpo leído de un archivo.
- **Importación**: un archivo que u-fetch no reconoce se ofrece a los plugins activos en todas las colecciones.
- **Exportación**: el formato aparece en la lista de exportación. El plugin recibe las peticiones y sus carpetas; lo que no recibe (autenticación, scripts, entornos…) se indica después de exportar.
- **Generación de código**: el generador aparece en la lista de generadores. Los secretos se ocultan antes de pasárselos.
- **Función**: escriba `{{fn:nombre argumento}}` donde se acepte una variable, por ejemplo `{{fn:upper hola}}`. Separe los argumentos con espacios, ponga entre comillas un argumento que los contenga y escriba `$nombre` para pasar el valor de una variable: `{{fn:sign "GET /items" $apiKey}}`.

## Seguridad

Un plugin se ejecuta aislado del resto de su equipo. Solo puede leer un archivo o una variable de entorno, o contactar con un servidor, si usted lo concedió, y se detiene si calcula durante demasiado tiempo o pide demasiada memoria. Un plugin de autenticación no puede enviar su petición a otro servidor sin ese permiso.

En cambio, recibe los datos que trata. Con acceso a la red, puede enviarlos a los servidores concedidos: instale solo plugins cuyo autor conozca.

Las peticiones hechas por un plugin no usan el proxy ni los certificados configurados en u-fetch.

## Escribir un plugin

Un plugin es un componente WebAssembly y un archivo `plugin.yaml`. El SDK de Rust y su plantilla de proyecto dan un punto de partida para cada tipo:

```bash
cargo generate --git https://github.com/AndryaThr/u-fetch crates/uf-plugin-sdk/template
```

```yaml
id: firma
name: Firma propia
version: 1.0.0
kind: auth # auth, importer, exporter, codegen o template-fn
permissions:
  - network:auth.ejemplo.test
  - files:cache
  - env:SIGNATURE_KEY
```

`files:` da acceso de lectura y escritura a una carpeta. Una ruta relativa parte de la carpeta de datos del plugin, que se elimina con él.
