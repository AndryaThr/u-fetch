# 52 : Éditeur OpenAPI/AsyncAPI et synchronisation

> La collection reste liée à sa spec : éditeur avec validation et linting, synchronisation dans les deux sens sans écraser les scripts ni les exemples, export OpenAPI et AsyncAPI.

**Phase :** P4 · **Dépend de :** [21](21-import-export-socle.md), [35](35-diff-merge-semantiques.md)

## Périmètre
- **Éditeur** OpenAPI 3.x / AsyncAPI (YAML ou JSON, fichier `specs/` de la collection) : validation en direct, **linting** (règles de type Spectral, configurables), aperçu, navigation par chemin et par schéma.
- **Synchronisation spec → collection** : quand la spec évolue, l'app propose un diff (endpoints ajoutés, supprimés, modifiés) et applique les changements **sans écraser les scripts et les exemples** ; correspondance par `operationId`, sinon méthode + chemin.
- **Synchronisation collection → spec** : chemins, méthodes, paramètres, corps, exemples (`examples`), auth (`securitySchemes`).
- **Export** OpenAPI 3.1 et AsyncAPI 2.x/3.x (canaux WebSocket, SSE, Socket.IO, MQTT ; messages enregistrés → exemples).
- Outils MCP `validate_against_spec`, `sync_from_spec`, `infer_schema` (plan 51).

## Backend de test
Spec OpenAPI modifiable via l'admin (ajout ou suppression d'endpoints) ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Spec → collection → modification de la spec : la synchronisation n'applique que le diff et préserve scripts et exemples.
- [ ] Export OpenAPI de la collection du backend : spec valide, réimportable sans perte.
