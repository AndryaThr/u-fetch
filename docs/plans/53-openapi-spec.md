# 53 : Éditeur OpenAPI/AsyncAPI et synchronisation

**Phase** P4 · **Statut** fait (Windows ; Linux à vérifier) · **Dépend de** 22, 36

## But
La collection reste liée à sa spec (`specs/`) : éditeur avec validation et linting, synchronisation dans les deux sens sans écraser scripts ni exemples, export OpenAPI 3.1 et AsyncAPI.

## À construire

### Cœur (`crates/uf-convert/src/openapi/`, portable)
- Lien spec ↔ collection : champ `spec: specs/openapi.yaml` dans le `Manifest` (ou `_folder.yaml` d'un dossier) ; chaque requête garde `ext.openapi.operationId`.
- Validation (OpenAPI 3.0/3.1/3.2, AsyncAPI 2.x/3.x) : structure + `$ref`. Linting : règles de type Spectral (opération sans `operationId`, sans description, réponse 2xx manquante, paramètres non décrits…), configurables dans `ufetch.yaml > specLint` (activer/désactiver, sévérité). Diagnostics avec position (ligne/colonne du YAML, grâce au parseur à positions).
- Spec → collection : `sync_from_spec(spec, collection) -> Vec<SyncChange { op, kind: Added | Removed | Modified, fields }>` ; correspondance par `operationId`, sinon méthode + chemin ; application qui ne touche ni `scripts` ni `*.examples/` ni `docs` modifiés localement (merge à trois voies du plan 36 avec la dernière spec synchronisée comme base, conservée dans `.ufetch/`).
- Collection → spec : chemins, méthodes, paramètres, bodies (schéma inféré si absent, plan 54), exemples, `securitySchemes` depuis l'auth ; diff montré avant écriture.
- Export OpenAPI 3.1 ; AsyncAPI 2.x/3.x pour WebSocket, SSE, Socket.IO, MQTT (messages enregistrés → exemples).

### UI
- Éditeur YAML/JSON (CodeMirror, schéma OpenAPI pour l'autocomplétion), diagnostics en direct, aperçu (liste des opérations, schémas), navigation par chemin et schéma.
- Écran de synchronisation : diff par opération, cases à cocher, appliquer.

### MCP
Outils `validate_against_spec`, `sync_from_spec`, `infer_schema` (plan 52).

## Backend de test
`/openapi.json` (plan 22) modifiable via l'admin : `PATCH /__admin/openapi` (ajouter/supprimer des endpoints), `POST /__admin/reset` restaure.

## Critères d'acceptation
- [x] Spec → collection → modification de la spec : la synchronisation n'applique que le diff et préserve scripts et exemples. *(`crates/uf-core/tests/specs.rs`, avec `PATCH /__admin/openapi` ; Windows ; Linux à vérifier)*
- [x] Export OpenAPI de la collection du backend : spec valide, réimportable sans perte. *(mêmes tests ; validée aussi par `openapi-spec-validator`, et les exports AsyncAPI du corpus par les schémas officiels 2.6 et 3.0 ; Windows ; Linux à vérifier)*

## Réalisé
- `crates/uf-convert` : `openapi/` découpé en import, grammaire (`grammar`), relecture (`check`), synchronisation (`sync`) et export (`export`) ; `asyncapi` lit et écrit 2.6 et 3.0 ; `infer` déduit un schéma des exemples.
- `crates/uf-core/src/specs.rs` : liste, lecture, enregistrement, lien, relecture, complétion, écarts et écriture. Un import OpenAPI garde son fichier dans `specs/` et le lie.
- Manifeste : `spec` et `specLint` ; `_folder.yaml` : `spec`.
- Application : outil « Spécifications », avec éditeur YAML/JSON (complétion, remarques en direct, plan du document) et écarts dans les deux sens, à cocher.
- Export : `openapi`, `asyncapi` (3.0) et `asyncapi-2` (2.6), dans l'application, le CLI et le serveur MCP.
- MCP : outils `check_spec` et `sync_from_spec`, ressource `ufetch://specs/{name}`.
- Backend de test : `PATCH /__admin/openapi` (`{ set, remove }`), annulé par `reset`.

## Décisions et écarts
- **Synchronisation : OpenAPI seulement.** Une spec AsyncAPI s'édite, se relit, s'importe et s'exporte, mais ne se synchronise pas.
- **Base du merge** : une par opération, dans `.ufetch/spec-base/<id du dossier>.yaml`. Ce dossier n'est pas partagé par Git : sur un clone neuf, il n'y a pas de base au départ.
- **Correspondance** par `operationId`, sinon par méthode et chemin.
- Une valeur changée des deux côtés garde la version locale ; l'écran la montre à part.
- Une requête supprimée ici est proposée à l'ajout, mais non cochée.
- **Collection → spec** : une opération absente de la collection reste dans la spec. `baseUrl` et l'auth de la racine ne se synchronisent pas.
- La réécriture d'un YAML ne garde que les commentaires du début du fichier. L'éditeur, lui, enregistre le texte tel quel.
- **Règles de relecture** : celles de u-fetch, dans l'esprit de Spectral ; pas de fichier `.spectral.yaml`. `specLint` change la gravité de chacune, ou l'éteint (`off`).
- MCP : `validate_against_spec` et `infer_schema` viendront avec le plan 54, qui valide les réponses.
- Mesures de vitesse : plan 65.
- UI vérifiée dans jsdom, pas encore dans l'application lancée.
