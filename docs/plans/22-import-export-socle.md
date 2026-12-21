# 22 : Import / export (socle et formats principaux)

**Phase** P1 · **Statut** fait (voir écarts) · **Dépend de** 03, 11 · Chaque protocole ajoute ses formats dans son plan.

## But
Pipeline commun par l'IR (`uf-model`) avec rapport, retour sans perte et import incrémental. Formats : Postman, Insomnia v4, Bruno, OpenAPI/Swagger (import), GraphQL SDL (import), HAR, cURL.

## Pipeline
```
fichier | URL saisie | presse-papiers
  → detect(bytes, name) -> Format   (extension + inspection : info._postman_id, __export_format, openapi/swagger, log.entries, "curl ")
  → Importer::import(input) -> (Vec<ImportedItem>, Report)
  → aperçu UI (arbre + rapport) → écriture via uf-store (nouvelle collection + git init, ou dossier existant)
Exporter::export(items) -> (Vec<OutputFile>, Report)
```

## À construire

### Crate `crates/uf-convert` (portable : aucun accès disque ni réseau ; l'URL est téléchargée par `uf-core`)
- `trait Importer { fn detect(&self, input: &Input) -> bool; fn import(&self, input: &Input) -> Result<Import, CoreError>; }`
- `trait Exporter { fn export(&self, items: &[ItemFile], opts: &ExportOptions) -> Result<Export, CoreError>; }`
- `Input { name, bytes, files: BTreeMap<String, Vec<u8>> /*dossier Bruno*/ }`.
- `Report { imported: u32, approximations: Vec<Note>, ignored: Vec<Note> }`, `Note { location /*chemin JSON ou fichier:ligne*/, code, args }` (codes traduits dans `locales/*/convert.ftl`). `--strict` (CLI) : échec si `ignored` non vide.
- `ext.<format>` : données sans équivalent conservées comme clé inconnue `ext: { postman: {...} }` de l'élément (les clés inconnues sont déjà préservées par `record!`), relues à l'export pour un retour sans perte.
- Import incrémental : `merge_into(existing: &Collection, import) -> Vec<Change>` ; correspondance par id d'origine (`ext.<format>.id`), sinon méthode + chemin + nom.
- Un module par format : `postman/` (v2.0, v2.1, environnements, globales), `insomnia/` (v4 JSON/YAML, sous-environnements, cookies), `bruno/` (parser `.bru` maison + `bruno.json`), `openapi/` (3.0, 3.1, 3.2, Swagger 2.0 ; `$ref` internes ; `$ref` externes fournis par `Input.files` ; un dossier par tag ; exemples depuis `examples`/`schema` ; `securitySchemes` → auth ; variables de serveur → variables de collection), `graphql_schema` (SDL ou introspection JSON → `specs/`), `har/` (1.2 import + export de l'historique), `curl/` (parser bash, `cmd` `^`, PowerShell `` ` ``) .
- Champ `scripts.dialect: pm | bru | insomnia | jetbrains` ajouté à `Scripts` ; les scripts ne sont jamais réécrits.
- Les ids : nouvel ULID par élément ; `order` généré dans l'ordre d'origine (`order::between`).

### Correspondances
- Variables : Postman/Bruno `{{var}}` identiques ; Insomnia `{{ _.var }}` → `{{var}}`, `{% response … %}` → enchaînement (lecture de la dernière réponse de la requête cible) + note d'approximation, `{% faker %}`/`{% uuid %}` → dynamiques ; OpenAPI `{server}` → variables de collection.
- Auth : basic, bearer, apikey, digest, oauth2, oauth1, awsv4, ntlm, hawk, edgegrid, asap, jwt, inherit ; sans équivalent → `ext` + note.
- Postman GraphQL → `.gql.yaml` (plan 20) ; Postman SOAP (enveloppe + SOAPAction) → `.soap.yaml` (plan 13).
- Exemples → `*.examples/` ; descriptions → `docs` ; variables de collection → `_folder.yaml` racine ; valeurs courantes ignorées sauf `--with-current-values` (→ `.ufetch/overrides.yaml`) ; variables secrètes ou au nom évocateur (`token`, `password`, `secret`, `key`) → proposées au trousseau (plan 15).
- Fichiers référencés par un chemin d'une autre machine : note + rattachement proposé dans l'UI.

### Cœur et UI
- `uf-core::import::{preview(input), apply(preview, target)}` ; téléchargement d'une URL saisie (moteur HTTP, action explicite de l'utilisateur).
- Collage dans la barre d'URL : commande cURL détectée → requête remplie.
- UI : menu Importer, glisser-déposer (fichiers, dossiers), collage détecté, assistant format → aperçu → rapport → cible. Exporter par collection, dossier ou requête.
- CLI `ufetch import|export|convert` : plan 34.

## Corpus et qualité
- `tests/corpus/<format>/` : exports réels anonymisés, collections publiques, cas limites (Unicode, bodies binaires, 5 000 requêtes, 10 niveaux, toutes les auth).
- Allers-retours : `format → IR → format` sémantiquement identique (comparaison JSON normalisée) ; `A → IR → B → IR` préserve ce que B sait représenter ; `proptest` IR → export → import.
- Exécution des collections du corpus contre le backend de test.
- Fuzzing : étendre `cargo xtask fuzz` à chaque parser (curl, bru, JSON Postman, OpenAPI) ; campagne longue en nightly (plan 69).

## Backend de test
`GET /openapi.json` : spec OpenAPI 3.1 décrivant les routes du backend (générée depuis le `Router` + descriptions, ou écrite à la main et testée).

## Critères d'acceptation
- [x] Une collection Postman réelle de plus de 500 requêtes s'importe, et ses requêtes sans script donnent les mêmes résultats que dans Postman. — `crates/uf-core/tests/import.rs` : collection v2.1 **générée** de 520 requêtes (10 niveaux de dossiers, GET/POST/PUT/PATCH/DELETE, raw JSON, urlencoded, form-data, basic/bearer/apikey/noauth, variables de collection, en-têtes et paramètres désactivés) importée, écrite, envoyée par le vrai moteur ; chaque requête reçue (`/__admin/log`) est comparée à ce que décrit la collection (méthode, chemin, query, Authorization, body). À rejouer sur un export Postman réel.
- [x] Spec du backend importée → requêtes qui passent sans retouche. — `GET /openapi.json` téléchargé par le moteur, importé en nouvelle collection, ses 18 requêtes envoyées : toutes en 2xx.
- [x] Allers-retours sans perte sur tout le corpus des formats du plan. — `tests/corpus/` (Postman v2.0/v2.1, environnement, Insomnia, OpenAPI, Swagger YAML, HAR, cURL bash/PowerShell, SDL) : tout s'importe ; Postman `→ IR → Postman → IR` identique et l'export est un point fixe (seul format exporté vers lui-même ; HAR : export → import testé).
- [x] Chaque parser résiste au fuzzing (nightly). — `crates/uf-convert/tests/fuzz.rs` dans `cargo xtask fuzz` (avec uf-store) : aucune panique, et toute collection Postman lisible revient sans perte par l'export ; ~5 M d'entrées sur 10 graines sans échec. Campagne nightly : plan 69.

## Pièges
- `uf-convert` reste wasm32 : pas de `std::fs`, pas de réseau, pas de `rayon` obligatoire.
- Le « même résultat que dans Postman » se compare via le journal du backend de test (requêtes émises).

## Écarts
- **IR** (`uf-convert::ir`) : `Import { format, name, root: Folder, items: Vec<ImportItem>, environments, files, secrets, report }`, `ImportItem::{Folder, Request (+ exemples), Graphql, Soap}`. Pas de traits `Importer`/`Exporter` : une fonction `import(input, ids)` par module et `uf_convert::{detect, import}` qui aiguille (une seule implémentation par format). Identifiants fournis par l'appelant (crate portable).
- **Retour sans perte** : ce que l'IR ne représente pas reste sous `ext.postman` (clés inconnues de l'item, `$request`, `$body`, `$auth` pour le reste de ces objets, scripts `event`, ids Postman, `protocolProfileBehavior`, auth sans équivalent, body de mode inconnu). Les objets JSON de `ext` sont rangés par clé triée. Le champ `scripts.dialect` n'est pas ajouté au modèle : les scripts restent dans `ext.postman.event` (note `scripts-kept`), jamais exécutés ni réécrits.
- **Secrets** : variables d'environnement `secret` (Postman) ou au nom évocateur (`token`, `password`, `secret`, `key`…) : la valeur quitte le fichier et va au trousseau (`import::store_secrets`), note `secret-suggested`.
- **OpenAPI** : 3.0/3.1/3.2 et Swagger 2.0, JSON ou YAML (sous-ensemble strict d'`uf-store` : pas d'ancres) ; `$ref` internes et externes (`Input.files` : fichiers JSON/YAML voisins) ; un dossier par tag ; `baseUrl` + variables de serveur ; `securitySchemes` basic/bearer/digest/apiKey (`{{username}}`, `{{token}}`, `{{apiKey}}`), autres → `Other` + note ; exemples tirés de `example(s)`/schéma ; webhooks ignorés (note).
- **Insomnia v4** (JSON/YAML) : premier espace de travail, dossiers, requêtes, GraphQL, env. de base → variables de collection, sous-environnements → environnements ; `{{ _.x }}` → `{{x}}` ; balises `{% %}` gardées en texte (note) ; cookie jar ignoré (note).
- **HAR** : import (réponse → exemple, en-têtes calculés et pseudo-en-têtes retirés) ; `har::export(exchanges)` écrit un HAR 1.2, sans UI d'export de l'historique pour l'instant.
- **Schéma GraphQL** : SDL ou introspection → `specs/<nom>.graphql`.
- **Cœur** (`uf-core::import`) : `preview`, `summary` (aperçu pour l'UI), `apply_new` (nouvelle collection + commit `chore: import from <format>`), `apply_into` (nouveau dossier qui porte les réglages de la racine importée ; un import sans éléments n'écrit que ses environnements/fichiers), `read_collection` + `export_postman`, `download` (URL saisie, moteur HTTP), `curl_request`.
- **UI** : « Importer… » sur l'accueil (nouvelle collection) et dans une collection (choix de la destination), sources fichier / URL / texte collé, aperçu (arbre, environnements, fichiers, secrets, approximations, non importé) ; « Exporter (Postman) » ; commande cURL collée dans la barre d'URL → requête remplie (nom et id gardés).
- **Non fait** : Bruno (`.bru`), import incrémental (`merge_into`), `--with-current-values`, glisser-déposer, export Insomnia/Bruno/OpenAPI, export HAR depuis l'historique dans l'UI, export d'un dossier depuis l'arbre (la commande accepte `folder`), rattachement guidé des fichiers référencés par un chemin d'une autre machine, `proptest` IR → export → import (le fuzzing par mutation couvre l'aller-retour Postman), CLI (plan 34).
