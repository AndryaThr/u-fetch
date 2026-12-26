---
summary: Compruebe una respuesta o prepare una petición en JavaScript. Los scripts se ejecutan en un entorno aislado, y solo después de que usted apruebe la colección.
badge: desktop
next: automations.md, cli/run.md, plugins.md
---

# Scripts y pruebas

Los scripts se escriben en JavaScript. Una colección, una carpeta y una solicitud pueden tener dos cada una: uno **antes de la solicitud** y otro **después de la respuesta**. Se ejecutan en este orden: colección, carpetas, solicitud.

```js
const user = pm.response.json();

pm.test("el usuario está activo", () => {
  pm.response.to.have.status(200);
  pm.expect(user.active).to.eql(true);
});

pm.environment.set("userId", user.id);
```

Los scripts de Postman funcionan sin cambios: su comportamiento se compara con el entorno aislado del propio Postman.

## Aprobar una colección

Los scripts de una colección importada, clonada o añadida no se ejecutan hasta que elige **Aprobar scripts**. Léalos antes: un script puede enviar solicitudes.

Un script no tiene acceso a sus archivos, ni a otros programas, ni a la red fuera de `pm.sendRequest`. Se detiene después de 10 segundos, o al superar 64 MB de memoria; ambos límites se cambian en los ajustes.

## El objeto `pm`

| Nombre                                                                   | Uso                                                                                 |
| ------------------------------------------------------------------------ | ----------------------------------------------------------------------------------- |
| `pm.test(nombre, fn)`, `pm.expect(valor)`                                | Pruebas, con las aserciones de Chai                                                 |
| `pm.request`                                                             | Método, dirección, cabeceras y cuerpo; se puede cambiar antes de la solicitud       |
| `pm.response`                                                            | `code`, `status`, `headers`, `responseTime`, `json()`, `text()`, `to.have.status()` |
| `pm.variables`, `pm.environment`, `pm.collectionVariables`, `pm.globals` | `get`, `set`, `unset`, `has`, `toObject`, `replaceIn`                               |
| `pm.iterationData`                                                       | Línea actual del archivo de datos                                                   |
| `pm.cookies`                                                             | Cookies de la respuesta; `pm.cookies.jar()` lee y cambia las de la colección        |
| `pm.sendRequest(solicitud, callback)`                                    | Envía otra solicitud; también devuelve una promesa                                  |
| `pm.execution.setNextRequest(nombre)`, `pm.execution.skipRequest()`      | Cambia el orden de una ejecución                                                    |
| `pm.info`                                                                | Nombre de la solicitud, número de la iteración                                      |
| `pm.visualizer.set(plantilla, datos)`                                    | Muestra la respuesta con su plantilla Handlebars                                    |
| `pm.require("lib/tools")`                                                | Carga `scripts/lib/tools.js` de la colección                                        |

### Cookies

```js
const jar = pm.cookies.jar();
jar.set("https://api.example.com", "theme", "dark", (error) => {
  if (error) console.error(error);
});
```

Están disponibles `get`, `getAll`, `set`, `unset` y `clear`. Actúan sobre las cookies de la colección y no existen en una prueba de carga.

## El objeto `uf`

| Nombre                                                                               | Uso                                                     |
| ------------------------------------------------------------------------------------ | ------------------------------------------------------- |
| `uf.output(nombre, valor)`, `uf.steps`                                               | Valores que pasan entre los pasos de una automatización |
| `uf.graphql.data(ruta)`, `uf.graphql.errors()`                                       | Respuesta GraphQL                                       |
| `uf.xml.xpath(ruta, espaciosDeNombres)`                                              | Valor de una respuesta XML                              |
| `uf.soap.body()`, `uf.soap.fault()`                                                  | Respuesta SOAP                                          |
| `uf.rt.send()`, `uf.rt.emit()`, `uf.rt.publish()`, `uf.rt.expect()`, `uf.rt.close()` | Conexión WebSocket, Socket.IO o MQTT abierta            |
| `uf.grpc.send()`, `uf.grpc.end()`, `uf.grpc.cancel()`, `uf.grpc.status()`            | Llamada gRPC en curso                                   |

## Bibliotecas

`require()` da `chai`, `lodash`, `moment`, `crypto-js`, `ajv`, `tv4`, `xml2js`, `cheerio`, `csv-parse/sync`, `uuid`, `postman-collection` y los módulos `assert`, `buffer`, `events`, `path`, `punycode`, `querystring`, `stream`, `string_decoder`, `url` y `util`.

`Intl` y los formatos de fecha por idioma no existen: use `moment`.

## Scripts de otras herramientas

Un script importado conserva su lenguaje: `dialect: insomnia`, `bru` o `jetbrains` en el archivo. Sin dialecto, un script usa `pm`.
