# 53 : Éditeur OpenAPI/AsyncAPI et synchronisation

**Phase** P4 · **Statut** à faire · **Dépend de** 22, 36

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
- [ ] Spec → collection → modification de la spec : la synchronisation n'applique que le diff et préserve scripts et exemples.
- [ ] Export OpenAPI de la collection du backend : spec valide, réimportable sans perte.
