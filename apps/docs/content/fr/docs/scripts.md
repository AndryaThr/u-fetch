---
summary: Vérifiez une réponse ou préparez une requête en JavaScript. Les scripts tournent dans un bac à sable, et seulement après votre accord pour la collection.
badge: desktop
next: automations.md, cli/run.md, plugins.md
---

# Scripts et tests

Les scripts s’écrivent en JavaScript. Une collection, un dossier et une requête peuvent chacun en avoir deux : un **avant la requête**, un **après la réponse**. Ils s’exécutent dans cet ordre : collection, dossiers, requête.

```js
const user = pm.response.json();

pm.test("l’utilisateur est actif", () => {
  pm.response.to.have.status(200);
  pm.expect(user.active).to.eql(true);
});

pm.environment.set("userId", user.id);
```

Les scripts Postman fonctionnent sans être modifiés : leur comportement est comparé à celui du bac à sable de Postman lui-même.

## Approuver une collection

Les scripts d’une collection importée, clonée ou ajoutée ne s’exécutent pas tant que vous n’avez pas choisi **Approuver les scripts**. Lisez-les avant : un script peut envoyer des requêtes.

Un script n’a accès ni à vos fichiers, ni aux autres programmes, ni au réseau en dehors de `pm.sendRequest`. Il est arrêté après 10 secondes, ou au-delà de 64 Mo de mémoire ; les deux limites se changent dans les paramètres.

## L’objet `pm`

| Nom                                                                      | Rôle                                                                                |
| ------------------------------------------------------------------------ | ----------------------------------------------------------------------------------- |
| `pm.test(nom, fn)`, `pm.expect(valeur)`                                  | Tests, avec les assertions de Chai                                                  |
| `pm.request`                                                             | Méthode, adresse, en-têtes et corps ; modifiable avant la requête                   |
| `pm.response`                                                            | `code`, `status`, `headers`, `responseTime`, `json()`, `text()`, `to.have.status()` |
| `pm.variables`, `pm.environment`, `pm.collectionVariables`, `pm.globals` | `get`, `set`, `unset`, `has`, `toObject`, `replaceIn`                               |
| `pm.iterationData`                                                       | Ligne en cours du fichier de données                                                |
| `pm.cookies`                                                             | Cookies de la réponse ; `pm.cookies.jar()` lit et change ceux de la collection      |
| `pm.sendRequest(requête, callback)`                                      | Envoie une autre requête ; rend aussi une promesse                                  |
| `pm.execution.setNextRequest(nom)`, `pm.execution.skipRequest()`         | Change l’ordre d’une exécution                                                      |
| `pm.info`                                                                | Nom de la requête, numéro de l’itération                                            |
| `pm.visualizer.set(gabarit, données)`                                    | Affiche la réponse avec votre gabarit Handlebars                                    |
| `pm.require("lib/tools")`                                                | Charge `scripts/lib/tools.js` de la collection                                      |

### Cookies

```js
const jar = pm.cookies.jar();
jar.set("https://api.example.com", "theme", "dark", (error) => {
  if (error) console.error(error);
});
```

`get`, `getAll`, `set`, `unset` et `clear` sont disponibles. Ils agissent sur les cookies de la collection, et n’existent pas dans un test de charge.

## L’objet `uf`

| Nom                                                                                  | Rôle                                                  |
| ------------------------------------------------------------------------------------ | ----------------------------------------------------- |
| `uf.output(nom, valeur)`, `uf.steps`                                                 | Valeurs passées entre les étapes d’une automatisation |
| `uf.graphql.data(chemin)`, `uf.graphql.errors()`                                     | Réponse GraphQL                                       |
| `uf.xml.xpath(chemin, espacesDeNoms)`                                                | Valeur d’une réponse XML                              |
| `uf.soap.body()`, `uf.soap.fault()`                                                  | Réponse SOAP                                          |
| `uf.rt.send()`, `uf.rt.emit()`, `uf.rt.publish()`, `uf.rt.expect()`, `uf.rt.close()` | Connexion WebSocket, Socket.IO ou MQTT ouverte        |
| `uf.grpc.send()`, `uf.grpc.end()`, `uf.grpc.cancel()`, `uf.grpc.status()`            | Appel gRPC en cours                                   |

## Bibliothèques

`require()` donne `chai`, `lodash`, `moment`, `crypto-js`, `ajv`, `tv4`, `xml2js`, `cheerio`, `csv-parse/sync`, `uuid`, `postman-collection`, et les modules `assert`, `buffer`, `events`, `path`, `punycode`, `querystring`, `stream`, `string_decoder`, `url` et `util`.

`Intl` et les formats de date par langue n’existent pas : utilisez `moment`.

## Scripts d’autres outils

Un script importé garde son langage : `dialect: insomnia`, `bru` ou `jetbrains` dans le fichier. Sans dialecte, un script utilise `pm`.
