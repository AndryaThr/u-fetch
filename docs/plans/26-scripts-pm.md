# 26 : Scripts et API `pm.*`

**Phase** P2 · **Statut** fait (Windows ; Linux et app lancée à vérifier ; banc : plan 65) · **Dépend de** 02 (spike QuickJS), 13, 14

## But
Exécuter les scripts Postman tels quels : QuickJS sandboxé, API `pm.*` complète, bibliothèques du sandbox Postman, dialectes `insomnia`, `bru`, `jetbrains`. Aucun script sans approbation de la collection.

## Réutiliser
- `bench/src/spikes/js.rs` : création de contexte, chargement de bytecode (`Module::load`, `unsafe`), handler d'interruption (timeout), limite mémoire. Banc `js/*`.

## À construire

### Crate `crates/uf-script` (créée ici, non portable au départ ; le plan 66 traite le WASM)
- `#![deny(unsafe_code)]` sauf le chargement du bytecode : `#[allow(unsafe_code)]` local avec commentaire (le bytecode vient uniquement du build).
- **Pool** : N threads (N = nb de cœurs, ≤ 4), un `rquickjs::Runtime` par thread (pas `Send`), contexte neuf par exécution. Démarré en tâche de fond après le premier affichage. API : `ScriptPool::run(job: ScriptJob) -> ScriptResult` (canal).
- Limites par exécution (paramètres `scripts.timeoutMs` 10 000, `scripts.memoryMb` 64, plan 09) : `set_interrupt_handler` (échéance) et `set_memory_limit`. Erreurs `script-timeout`, `script-memory`, `script-error { message, line }`.
- `ScriptJob { phase: PreRequest | PostResponse, dialect, sources: Vec<(origin /*collection|dossier|requête*/, code)>, context: ScriptContext }` ; ordre d'exécution Postman : collection → dossiers → requête, pour chaque phase.
- `ScriptContext` : variables par portée (plan 14, modifiables, mutations renvoyées), requête (modifiable en pre-request), réponse (post-response), cookies (plan 19), `iterationData`, `info`.
- `ScriptResult` : mutations de variables, requête modifiée, tests (`{ name, passed, error, line }`), logs console, `nextRequest`/`skip`, requêtes `pm.sendRequest` effectuées.

### API `pm.*` (JS dans `crates/uf-script/js/pm/`, glue Rust minimale)
`pm.variables`, `pm.environment`, `pm.globals`, `pm.collectionVariables`, `pm.iterationData` (get/set/unset/has/toObject/replaceIn), `pm.request` (url, headers, body, method ; SDK Postman `Url`, `HeaderList`), `pm.response` (code, status, headers, json(), text(), responseTime, `to.have.status` …), `pm.cookies`, `pm.test`, `pm.expect` (chai), `pm.sendRequest` (passe par le moteur HTTP du plan 13 ; seule sortie réseau), `pm.execution.setNextRequest/skipRequest`, `pm.info`, `pm.require`. `pm.visualizer` : plan 59. Objet `uf` : `uf.output`, `uf.steps` (plans 31+), plus tard `uf.graphql`, `uf.xml`, `uf.soap`, `uf.ws`.

### Bibliothèques
- chai, lodash, moment, crypto-js, ajv, tv4, xml2js, cheerio, csv-parse, uuid, atob/btoa ; polyfills Buffer, url, querystring, timers.
- Sources : paquets npm (devDependencies d'un paquet `crates/uf-script/js/package.json`) regroupés en un fichier par bibliothèque (esbuild, format CommonJS) par `cargo xtask gen` ; fichiers regroupés commités dans `crates/uf-script/js/dist/`.
- `build.rs` compile chaque fichier en bytecode QuickJS (`include_bytes!` du résultat) ; chargement paresseux au premier `require`.
- Bibliothèque locale : `scripts/lib/*.js` de la collection, `pm.require('lib/x')`.

### Dialectes (`scripts.dialect`, plan 22)
`pm` natif ; `insomnia` (shim `insomnia = pm` + adaptations) ; `bru` (`bru.*`, `req`, `res`, `test()`, `expect`) ; `jetbrains` (`client.global.set`, `client.test`, `response.body`).

### Approbation (mode « non approuvé »)
- Table `trusted_collections(collection_id, path, approved_at)` dans la base globale (plan 11). Collection importée ou clonée : non approuvée. Scripts ignorés (avec bandeau) jusqu'à confirmation. Aucun script à l'ouverture, jamais.

### Éditeur et console (UI)
- CodeMirror : autocomplétion `pm.*`/`uf.*` (définitions `.d.ts` embarquées), lint (`oxc` côté cœur : commande `script_lint(code, dialect)`), snippets d'assertions.
- Console : logs, échanges réseau bruts, erreurs avec ligne, filtres, police « console » (plan 07).
- Paramètres « Scripts » ajoutés au plan 09.

## Backend de test (`tests/server/src/routes/products.js`)
CRUD `/products/:id` (GET, POST, PUT, PATCH, DELETE ; 422 avec détails si invalide ; Bearer de `/auth/login`). Réponses variées (JSON imbriqué, XML, texte, headers multiples) pour `pm-compat`.

## Suite `pm-compat`
- `tests/pm-compat/cases/*.yaml` : `{ name, dialect, script, phase, request, response?, expected: { tests, variables, logs } }`.
- Runner : test Rust `crates/uf-script/tests/pm_compat.rs` qui calcule le taux de réussite et échoue sous le seuil (95 % en P2) ; écarts connus listés dans `tests/pm-compat/KNOWN.md`.

## Banc
`script/pre_request_simple` (contexte + `pm.environment.set` + `pm.request.headers.add`) ; budget 5 ms.

## Tests
- Timeout sur `while(true){}` ; limite mémoire sur une allocation sans fin.
- Collection clonée : aucun script exécuté avant approbation.
- Requête sans script : le pool n'est pas sollicité.

## Critères d'acceptation
- [x] `pm-compat` : ≥ 95 % de réussite ; écarts documentés (objectif 99 % en P6). Au plan 65 : seuil porté à 99 %, 154/154, dont 11 groupes comparés au vrai bac à sable de Postman ; voir `tests/pm-compat/KNOWN.md`.
- [x] Script pre-request simple < 5 ms (banc `script`, plan 65). 0,57 ms sous Windows, 0,59 ms sous Linux.
- [x] Un script en boucle infinie est interrompu au timeout ; un script qui alloue sans fin est arrêté à la limite mémoire.
- [x] Une collection clonée n'exécute aucun script avant approbation. Test de l'approbation par collection et par dossier ; ajout, clonage et déplacement restent non approuvés.
