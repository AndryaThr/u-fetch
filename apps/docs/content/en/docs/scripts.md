---
summary: Check a response or prepare a request in JavaScript. Scripts run in a sandbox, and only after you approve the collection.
badge: desktop
next: automations.md, cli/run.md, plugins.md
---

# Scripts and tests

Scripts are written in JavaScript. A collection, a folder and a request can each have two of them: one **before the request**, one **after the response**. They run in this order: collection, folders, request.

```js
const user = pm.response.json();

pm.test("the user is active", () => {
  pm.response.to.have.status(200);
  pm.expect(user.active).to.eql(true);
});

pm.environment.set("userId", user.id);
```

Postman scripts run without being changed: the behaviour is compared with the sandbox of Postman itself.

## Approve a collection

The scripts of a collection you imported, cloned or added do not run until you choose **Approve scripts**. Read them first: a script can send requests.

A script has no access to your files, to other programs or to the network outside `pm.sendRequest`. It is stopped after 10 seconds, or beyond 64 MB of memory; both limits can be changed in the settings.

## The `pm` object

| Name                                                                     | Use                                                                                   |
| ------------------------------------------------------------------------ | ------------------------------------------------------------------------------------- |
| `pm.test(name, fn)`, `pm.expect(value)`                                  | Tests, with the assertions of Chai                                                    |
| `pm.request`                                                             | Method, address, headers and body; can be changed before the request                  |
| `pm.response`                                                            | `code`, `status`, `headers`, `responseTime`, `json()`, `text()`, `to.have.status()`   |
| `pm.variables`, `pm.environment`, `pm.collectionVariables`, `pm.globals` | `get`, `set`, `unset`, `has`, `toObject`, `replaceIn`                                 |
| `pm.iterationData`                                                       | Current line of the data file                                                         |
| `pm.cookies`                                                             | Cookies of the response; `pm.cookies.jar()` reads and changes those of the collection |
| `pm.sendRequest(request, callback)`                                      | Sends another request; also returns a promise                                         |
| `pm.execution.setNextRequest(name)`, `pm.execution.skipRequest()`        | Changes the order of a run                                                            |
| `pm.info`                                                                | Name of the request, number of the iteration                                          |
| `pm.visualizer.set(template, data)`                                      | Shows the response with your own Handlebars template                                  |
| `pm.require("lib/tools")`                                                | Loads `scripts/lib/tools.js` from the collection                                      |

### Cookies

```js
const jar = pm.cookies.jar();
jar.set("https://api.example.com", "theme", "dark", (error) => {
  if (error) console.error(error);
});
```

`get`, `getAll`, `set`, `unset` and `clear` are available. They act on the cookies of the collection, and are not available in a load test.

## The `uf` object

| Name                                                                                 | Use                                              |
| ------------------------------------------------------------------------------------ | ------------------------------------------------ |
| `uf.output(name, value)`, `uf.steps`                                                 | Values passed between the steps of an automation |
| `uf.graphql.data(path)`, `uf.graphql.errors()`                                       | GraphQL response                                 |
| `uf.xml.xpath(path, namespaces)`                                                     | Value of an XML response                         |
| `uf.soap.body()`, `uf.soap.fault()`                                                  | SOAP response                                    |
| `uf.rt.send()`, `uf.rt.emit()`, `uf.rt.publish()`, `uf.rt.expect()`, `uf.rt.close()` | Open WebSocket, Socket.IO or MQTT connection     |
| `uf.grpc.send()`, `uf.grpc.end()`, `uf.grpc.cancel()`, `uf.grpc.status()`            | gRPC call in progress                            |

## Libraries

`require()` gives `chai`, `lodash`, `moment`, `crypto-js`, `ajv`, `tv4`, `xml2js`, `cheerio`, `csv-parse/sync`, `uuid`, `postman-collection`, and the modules `assert`, `buffer`, `events`, `path`, `punycode`, `querystring`, `stream`, `string_decoder`, `url` and `util`.

`Intl` and the date formats by language are not available: use `moment`.

## Scripts of other tools

An imported script keeps its language: `dialect: insomnia`, `bru` or `jetbrains` in the file. Without a dialect, a script uses `pm`.
