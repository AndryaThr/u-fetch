# Venir de Bruno

Bruno también guarda sus colecciones en archivos. u-fetch lee su formato YAML, OpenCollection.

## 1. Preparar la colección

Si su colección tiene archivos `.bru`, conviértala al formato YAML en Bruno, o expórtela como archivo OpenCollection. Los archivos `.bru` no se leen.

## 2. Importar

- En la aplicación, elija **Importar…** e indique el archivo YAML exportado.
- En la línea de comandos, indique el archivo, o la carpeta que contiene `opencollection.yml`:

```bash
ufetch import ./mi-coleccion-bruno --directory ./shop
```

## Lo que encontrará

| En Bruno                      | En u-fetch                                   |
| ----------------------------- | -------------------------------------------- |
| Carpetas, solicitudes         | Lo mismo, un archivo por solicitud           |
| Entornos                      | Entornos; los secretos van al llavero        |
| Scripts `bru.*`, `req`, `res` | Los mismos scripts, con `dialect: bru`       |
| Repositorio Git               | Un repositorio Git, con una fusión por campo |
| `bru run`                     | [`ufetch run`](../cli/run.md)                |

## Qué comprobar

- Las **variables leídas del sistema**, `{{process.env.NAME}}`, no tienen equivalente. Sustituya cada una por una variable secreta del entorno; `UFETCH_VAR_NAME` da entonces su valor en un terminal.
- Lea el informe, luego los scripts, y elija **Aprobar scripts**.

Para volver atrás, exporte la colección en formato Bruno.
