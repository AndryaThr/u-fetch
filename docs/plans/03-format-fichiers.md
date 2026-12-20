# 03 : Format de fichiers d'une collection

**Phase** P0 · **Statut** fait · **Dépend de** 02 · **Utilisé par** tous les plans qui lisent ou écrivent une collection

## But
Un fichier YAML canonique par élément : lisible, diff minimal, chargement parallèle, versionné. Spécification de référence pour tout nouveau type de fichier.

## Arborescence d'une collection

```
mon-api/                         une collection = un dépôt git (plan 11)
├── ufetch.yaml                  manifeste (Kind::Manifest)
├── .gitignore                   généré : GITIGNORE
├── environments/*.yaml          environnements (Kind::Environment) ; *.secrets.age (plan 15)
├── collection/
│   ├── _folder.yaml             réglages de la collection (Kind::Folder)
│   └── users/
│       ├── _folder.yaml
│       ├── get-user.req.yaml    (Kind::Request)
│       ├── get-user.body.json   body externalisé (> 64 Ko)
│       └── get-user.examples/200-ok.yaml   (Kind::Example)
├── automations/*.auto.yaml      plans 31–33
├── exports/                     sorties d'automatisation, ignoré
├── scripts/lib/                 modules partagés (plan 26)
├── specs/  protos/              copies hors ligne (plans 46, 47, 53)
└── .ufetch/                     LOCAL, ignoré : local.db, overrides.yaml, tmp/
```

Extensions par type : `.req.yaml` (fait), `.gql.yaml` (20), `.soap.yaml` (13/46), `.ws.yaml` (42), `.sse.yaml` (43), `.sio.yaml` (44), `.grpc.yaml` (47), `.mqtt.yaml` (48), `.mcp.yaml` (51), `.auto.yaml` (31). Chaque type est spécifié et ajouté au parseur par son plan.

## Règles de l'émetteur canonique
- UTF-8, LF, retour à la ligne final, indentation 2 espaces.
- Ordre des clés = ordre de déclaration dans `record!`. Jamais alphabétique.
- Multiligne en bloc `|`. Scalaire nu si `yaml::plain_safe`, sinon guillemets doubles.
- Sous-ensemble strict : pas d'ancre, alias, tag, ni document multiple (erreur `yaml-unsupported`). Scalaires non typés : le schéma décide (pas de `no` → `false`).
- Valeurs par défaut omises (`def(v)` dans `record!`). Aucune donnée volatile (dates, état d'UI, valeurs courantes).
- Clés inconnues conservées à la réécriture. Commentaires de tête conservés (`ItemFile::header`).
- Écriture atomique (`FsStorage` : fichier temporaire puis `rename`).
- `id` : ULID stable ; les liens passent par l'id. Nom de fichier = slug du nom (renommer = `git mv` + champ `name`).
- `order` : clé d'indexation fractionnaire (`uf_model::order::between`) ; déplacer ne réécrit que le fichier déplacé ; sans `order`, tri par nom.

## Exemples de fichiers

```yaml
# ufetch.yaml
format: 1
id: 01JFQ3ZK8Y6V2M4N7P9R0S1T2U
name: Mon API
defaultEnvironment: dev
settings:                     # forme commune avec settings.yaml (plan 09), requestDefaults seulement
  requestDefaults:
    timeoutMs: 30000
    followRedirects: true
```

```yaml
# collection/users/get-user.req.yaml
format: 1
id: 01JFQ40A1B2C3D4E5F6G7H8J9K
name: Get user
order: a1
method: GET
url: "{{baseUrl}}/users/:userId"
pathParams:
  - name: userId
    value: "{{userId}}"
params:
  - name: debug
    value: "true"
    enabled: false
headers:
  - name: Accept
    value: application/json
body:
  type: json        # none | json | xml | text | html | javascript | form | urlencoded | binary
  content: |
    { "name": "{{$randomFullName}}" }
auth:
  type: inherit
scripts:
  postResponse: |
    pm.test("status 200", () => pm.response.to.have.status(200));
docs: |
  Renvoie un utilisateur.
```

Body `form`/`urlencoded` : `fields: [{ name, type: text|file, value, src, enabled }]` (`contentType` par champ : à ajouter au plan 13). Body `binary` ou externalisé : `src: ./chemin` relatif à la collection.

```yaml
# environments/dev.yaml
format: 1
id: 01JFQ41...
name: dev
color: green
variables:
  - name: baseUrl
    value: https://dev.api.example.com
  - name: apiKey
    secret: true      # pas de valeur dans le fichier (plan 15)
```

```yaml
# collection/users/get-user.examples/200-ok.yaml
format: 1
id: 01JFQ42...
name: 200 OK
request:            # surcharge facultative : method, url, params, headers, body
  params:
    - name: expand
      value: profile
response:
  status: 200
  headers:
    - name: Content-Type
      value: application/json
  body: |
    { "id": 42, "name": "Ada" }
```

## Ce qui existe (code)

| Élément | Où |
|---|---|
| Arbre YAML ordonné `Node`, `Scalar { text, plain }`, `Map(Vec<(String, Node)>)` | `crates/uf-model/src/node.rs` |
| `FromNode`/`ToNode`, macros `record!` (genres `req`, `opt`, `list`, `def(v)`) et `string_enum!`, erreurs `format-invalid`, `format-missing-field` | `crates/uf-model/src/record.rs` |
| Types format 1 : `KeyValue`, `Settings`, `Manifest`, `Auth { kind = "type" }` (champs de chaque type d'auth conservés comme clés inconnues jusqu'au plan 16), `Scripts`, `BodyType`, `FieldType`, `FormField`, `Body`, `Request`, `Folder`, `Variable`, `Environment`, `RequestOverride`, `ExampleResponse`, `Example`, `FORMAT = 1` | `crates/uf-model/src/collection.rs` |
| `order::between(a, b)`, `order::is_valid` | `crates/uf-model/src/order.rs` |
| `yaml::parse` (erreurs `yaml-syntax`, `yaml-unsupported`, `yaml-duplicate-key`, `yaml-empty`), `yaml::emit`, `yaml::plain_safe` | `crates/uf-store/src/yaml.rs` |
| `Storage` (`read`, `write`, `list`, `exists`), `FsStorage`, `MemStorage`, `SKIPPED_DIRS` (`.ufetch`, `.git`, `exports`, `node_modules`) | `crates/uf-store/src/storage.rs` |
| `Kind::of(path)`, `Item`, `ItemFile { header, item, read_only }`, `read`, `write`, `format`, `is_formatted` ; version future → `read_only = Some(format-too-new)` | `crates/uf-store/src/file.rs` |
| `collection::load` (parallèle rayon ; `Collection { entries, issues, unsupported }`), `save` (externalise body > `EXTERNAL_BODY_BYTES`), `move_item`, `ignores_local_state`, `GITIGNORE` | `crates/uf-store/src/collection.rs` |
| Corpus d'aller-retour octet pour octet | `crates/uf-store/tests/canonical/` + `tests/canonical.rs` |
| Fuzzing par mutation (`cargo xtask fuzz`, `UF_FUZZ_SECONDS`, `UF_FUZZ_SEED`) | `crates/uf-store/tests/fuzz.rs` |
| JSON Schemas (schemars 1.2, `null` retiré des `Option`) | `crates/uf-model/tests/schemas.rs` → `schemas/*.schema.json` |

## Ajouter un type de fichier (procédure)
1. `record!` dans `uf-model` (ordre des champs = ordre canonique, attributs `#[schemars]` à la main).
2. Variante dans `Kind` (règle de chemin dans `Kind::of`) et `Item` (`from_node`, `to_node`) de `uf-store/src/file.rs` ; `order_mut` si le type a un `order`.
3. Fichier(s) dans `crates/uf-store/tests/canonical/` (aller-retour exact).
4. Schéma ajouté dans `crates/uf-model/tests/schemas.rs`, puis `cargo xtask gen`.

## Reste à faire ailleurs
- Génération d'ULID et slug : plan 11 (création d'éléments).
- Migrations `format: N` en mémoire, réécriture à la prochaine modification ; `ufetch migrate` : quand le format 2 arrive (plan 34 pour la commande).
- Watcher et bandeau « recharger / garder / comparer » : plan 12.
- `ufetch fmt [--check]` : plan 34 (`file::format` et `is_formatted` existent).

## Critères d'acceptation
- [x] Aller-retour lecture → écriture **à l'octet près** sur un corpus de fichiers canoniques.
- [x] Clés inconnues conservées ; fichiers d'une version future ouverts en lecture seule.
- [x] Déplacer un élément ne modifie qu'un fichier (clé `order`).
- [x] 10 000 fichiers chargés en < 500 ms (mesuré par le banc, plan 05).
- [x] JSON Schemas générés et vérifiés par `cargo xtask check` ; le parseur est couvert par `cargo xtask fuzz`.
