# 26 : Scripts et API `pm.*`

> Exécuter les scripts Postman **tels quels** : runtime QuickJS sandboxé, API `pm.*` complète, bibliothèques du sandbox Postman, shims `insomnia.*` et `bru.*`.

**Phase :** P2 · **Dépend de :** [02](02-spikes-techniques.md) (spike QuickJS), [13](13-editeur-requete-http.md), [14](14-variables-environnements.md)

## 1. Runtime
- **QuickJS** (`rquickjs`) : contexte créé en < 1 ms, aucune API système exposée.
- **Pool** de N runtimes (N = nb de cœurs, ≤ 4), un par thread ; contexte **neuf** à chaque exécution. Préparé en tâche de fond après le premier affichage.
- Timeout (défaut 10 s) et limite mémoire (défaut 64 Mo) par exécution (paramètres « Scripts », plan 09).
- Bibliothèques compilées une fois en **bytecode** au build, chargées au premier `require`.
- Polyfills ciblés : Buffer, url, querystring, timers.
- Requête sans script = aucun passage par QuickJS.

## 2. Scripts
- **Pre-request** et **post-response** aux niveaux collection, dossier et requête, dans l'ordre d'exécution de Postman.
- API **`pm.*` complète** : `pm.variables/environment/globals/collectionVariables/iterationData`, `pm.request`, `pm.response`, `pm.cookies`, `pm.test`, `pm.expect`, `pm.sendRequest`, `pm.execution.setNextRequest/skipRequest`, `pm.info`, `pm.require` (`pm.visualizer` : plan 59).
- **Bibliothèques** : chai, lodash, moment, crypto-js, ajv, tv4, xml2js, cheerio, csv-parse, uuid, atob/btoa, Buffer, url, querystring.
- **Bibliothèque locale** (≈ Package Library) : `scripts/lib/*.js` partagés par `pm.require('lib/x')`, versionnés dans le dépôt.
- **Dialectes** (`scripts.dialect`) : `pm` natif ; `insomnia` (shim `insomnia = pm` + adaptations) ; `bru` (`bru.*`, `req`, `res`, `test()`, `expect`) ; `jetbrains` (`client.global.set`, `client.test`, `response.body`). Les scripts importés fonctionnent sans conversion.
- Aides propres à u-fetch dans l'objet `uf` (`uf.output`, `uf.steps`, plus tard `uf.graphql`, `uf.xml`, `uf.soap`, `uf.ws`…).

## 3. Éditeur et console
- CodeMirror avec autocomplétion `pm.*` et `uf.*`, lint des scripts (`oxc`), **snippets** d'assertions courantes.
- **Console** : logs des scripts, échanges réseau bruts, erreurs avec ligne ; filtrable ; police « console ».

## 4. Sécurité
- **Aucun script exécuté à l'ouverture.** Une collection inconnue (importée, clonée) s'ouvre en mode **« non approuvé »** : scripts désactivés jusqu'à confirmation, comme dans VS Code.
- Seuls `pm.sendRequest` et les bibliothèques autorisées sortent du bac à sable.

## 5. Compatibilité
- Suite **`pm-compat`** : des centaines de scripts réels (docs Postman, collections publiques, cas limites) avec leur résultat attendu.

## Backend de test
CRUD `/products/:id` avec validation 422 ; réponses variées pour `pm-compat` ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] `pm-compat` : ≥ 95 % de réussite ; écarts documentés (objectif 99 % en P6).
- [ ] Script pre-request simple < 2 ms (banc).
- [ ] Un script en boucle infinie est interrompu au timeout ; un script qui alloue sans fin est arrêté à la limite mémoire.
- [ ] Une collection clonée n'exécute aucun script avant approbation.
