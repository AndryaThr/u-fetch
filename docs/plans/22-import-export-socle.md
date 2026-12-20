# 22 : Import / export (socle et formats principaux)

**Phase** P1 · **Statut** partiel (début : parseur cURL ; reste du socle et des formats à faire) · **Dépend de** 03, 11 · Chaque protocole ajoute ses formats dans son plan.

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
- [ ] Une collection Postman réelle de plus de 500 requêtes s'importe, et ses requêtes sans script donnent les mêmes résultats que dans Postman.
- [ ] Spec du backend importée → requêtes qui passent sans retouche.
- [ ] Allers-retours sans perte sur tout le corpus des formats du plan.
- [ ] Chaque parser résiste au fuzzing (nightly).

## Pièges
- `uf-convert` reste wasm32 : pas de `std::fs`, pas de réseau, pas de `rayon` obligatoire.
- Le « même résultat que dans Postman » se compare via le journal du backend de test (requêtes émises).
## Écarts (début d'implémentation)
- `uf-convert::curl` : `detect`, `parse` d'une commande cURL (shell POSIX, `cmd` `^`, PowerShell `` ` ``), options `-X/--request`, `-H/--header`, `-d/--data*`, `-F/--form`, `--url`, `-I/--head`, `-G/--get` ; renvoie `CurlImport` (méthode, URL, en-têtes, body texte ou formulaire).
- Tests unitaires : guillemets/échappements, corps JSON Unicode, continuations Windows/PowerShell, formulaire fichier, détection et erreurs de syntaxe.
- Non fait : conversion vers l'IR/écriture d'une collection, les parseurs Insomnia, Bruno, OpenAPI/Swagger, GraphQL SDL, HAR, les exportateurs, `preview/apply`, `merge_into`, l'UI d'import/export, le backend `/openapi.json`, le corpus et le fuzzing.
- `uf-convert::postman` : `detect` et `parse` d'une collection Postman v2.0/v2.1 JSON (dossiers imbriqués, méthode, URL raw, en-têtes actifs, body raw), notes pour auth/body non raw. Tests unitaires associés. Pas encore d'écriture dans l'IR ni de conversion des scripts/variables.
