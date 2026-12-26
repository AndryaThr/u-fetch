---
summary: Encadene peticiones, condiciones, bucles y archivos en un dibujo. El resultado es un archivo de texto que también se ejecuta en un terminal o a una hora fija.
badge: desktop
next: scripts.md, cli/schedule.md, load.md
---

# Automatizaciones

Una automatización ejecuta solicitudes en orden y pasa valores de una a otra: iniciar sesión, leer todas las páginas de una lista, escribir el resultado en un archivo. Es un archivo, `automations/<nombre>.auto.yaml`, que se modifica en la aplicación o a mano.

```yaml
format: 1
id: 01JFR0AB12CD34EF56GH78JK90
name: Exportar productos
steps:
  - id: login
    request: 01JFQ5LOGIN000000000000000
    extract:
      token: { from: body, path: $.access_token, secret: true }
  - id: products
    request: 01JFQ5PRODUCTS0000000000000
    with:
      authToken: "{{steps.login.token}}"
    paginate:
      {
        type: page,
        param: page,
        stopWhen: "{{ empty(steps.products.body.$.items) }}",
        maxPages: 500,
      }
    collect: $.items[*]
    reauth: { onStatus: [401], rerun: login }
outputs:
  - from: steps.products.collected
    file: exports/productos.csv
    format: csv
```

## Pasos

Un paso señala una solicitud de la colección (`request`, con `override` para cambiar una parte), contiene su propia solicitud (`http`, `graphql`, `soap`, `ws`, `sse`, `sio`, `grpc`, `mqtt`, `mcp`) o agrupa otros pasos (`group`, `branch`, `parallel`).

## Pasar un valor

`extract` lee un valor del cuerpo (JSONPath o XPath), una cabecera, una cookie, el estado, una expresión regular o un script. Después está disponible como `{{steps.<paso>.<valor>}}`. También están disponibles `{{steps.<paso>.status}}`, `.durationMs`, `.headers.<Nombre>` y `.body`.

Un valor marcado `secret` se oculta en los informes, los registros y el historial.

## Repetir

- `loop.forEach` recorre una lista, o las líneas de un archivo CSV o JSON. `times`, `while` y `until` son las otras formas.
- `paginate` sigue las páginas de una lista: `page`, `offset`, `cursor`, `link-header`, `next-url`, o `relay` para GraphQL.
- `collect` acumula los elementos de todas las páginas.

## Tiempo y fallos

- `delayMs`, `delayBeforeMs` y `rateLimit` frenan la ejecución.
- `timeoutMs` detiene una solicitud demasiado larga.
- `retry` lo intenta de nuevo tras un estado como 429 o 503, y espera más cada vez.
- `onError: continue` sigue después de un paso fallido. Por defecto, la ejecución se detiene.

## Condiciones

`if`, `while`, `until`, `breakWhen` y `stopWhen` toman una expresión entre `{{ }}`: comparaciones, `&&`, `||`, `!`, `len()`, `contains()` y `empty()`.

## Ejecutarla

En la aplicación, la cronología muestra cada paso en directo, y se puede empezar de nuevo desde cualquiera. En la línea de comandos:

```bash
ufetch run ./shop/automations/export.auto.yaml -e staging --input pageSize=50
```

Vea [`ufetch run`](cli/run.md), y [`ufetch schedule`](cli/schedule.md) para ejecutarla a una hora fija. Todos los campos están en la [referencia del formato](format-reference.md#automations-auto-yaml).
