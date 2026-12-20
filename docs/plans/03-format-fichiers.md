# 03 : Format de fichiers d'une collection

> Le format canonique sur disque : un fichier YAML par élément, diffable et fusionnable, lisible à la main. Toutes les fonctions qui lisent ou écrivent une collection reposent sur lui.

**Phase :** P0 (cœur du format) · **Dépend de :** [02](02-spikes-techniques.md) (crate YAML retenue) · **Suite :** [11 Gestionnaire de collections](11-gestionnaire-collections.md), [15 Secrets](15-secrets.md), [36 Diff et merge sémantiques](36-diff-merge-semantiques.md)

## 1. Objectifs

1. **Lisible et éditable à la main** dans n'importe quel éditeur.
2. **Diff minimal :** une modification dans l'UI ne change qu'un fichier, et seulement les lignes concernées.
3. **Merges rares et simples :** pas de fichier central que tout le monde modifie, pas de données volatiles.
4. **Rapide à charger :** les fichiers sont indépendants et se parsent en parallèle.
5. **Versionné :** chaque fichier porte un numéro de version de format, et les migrations sont automatiques.

## 2. Arborescence d'une collection

```
mon-api/                          ← une collection = un dépôt git (plan 11)
├── ufetch.yaml                   ← manifeste : nom, version de format, réglages partagés
├── .gitignore                    ← généré (§6)
├── environments/
│   ├── dev.yaml
│   ├── staging.yaml
│   └── prod.secrets.age          ← secrets d'équipe chiffrés (plan 15)
├── collection/
│   ├── _folder.yaml              ← auth, headers, variables, scripts de la collection
│   ├── users/
│   │   ├── _folder.yaml
│   │   ├── list-users.req.yaml
│   │   ├── get-user.req.yaml
│   │   └── get-user.examples/
│   │       ├── 200-ok.yaml
│   │       └── 404-not-found.yaml
│   ├── chat.ws.yaml              ← WebSocket (plan 42)
│   ├── notifications.sse.yaml    ← SSE (plan 43)
│   ├── jeu.sio.yaml              ← Socket.IO (plan 44)
│   ├── orders.grpc.yaml          ← gRPC (plan 47)
│   ├── search.gql.yaml           ← GraphQL (plan 20)
│   └── get-product.soap.yaml     ← SOAP (plan 46)
├── automations/                  ← enchaînements de requêtes (plans 31 à 33)
│   └── export-produits.auto.yaml
├── exports/                      ← sorties d'automatisation par défaut (ignoré par git)
├── scripts/lib/                  ← modules partagés (pm.require, plan 26)
├── specs/                        ← openapi.yaml, *.graphql, *.wsdl, *.xsd (copies hors ligne)
├── protos/                       ← fichiers .proto (optionnel)
└── .ufetch/                      ← LOCAL, jamais commité
    ├── local.db                  ← historique, cache d'index, état de l'UI
    ├── overrides.yaml            ← « valeurs courantes » des variables
    └── tmp/                      ← bodies volumineux (spill)
```

L'extension indique le type d'élément : `.req.yaml`, `.gql.yaml`, `.soap.yaml`, `.ws.yaml`, `.grpc.yaml`, `.sse.yaml`, `.mqtt.yaml`, `.sio.yaml`, `.mcp.yaml`, `.auto.yaml`. Le plan 03 définit le schéma commun et celui de `.req.yaml`. Chaque type est **spécifié dans le plan de sa fonction**, et ajouté au parseur en même temps qu'elle.

## 3. Règles de sérialisation (émetteur canonique)

| Règle | Pourquoi |
|---|---|
| UTF-8, fins de ligne LF, retour à la ligne final, indentation de 2 espaces | Diffs identiques quel que soit l'OS |
| **Ordre des clés fixé par le schéma**, jamais alphabétique ni aléatoire | Stabilité des diffs |
| Chaînes multilignes en bloc littéral `\|`. Chaînes simples sans guillemets si c'est sans ambiguïté, sinon entre guillemets doubles | Lisibilité, scripts diffables ligne à ligne |
| Sous-ensemble YAML strict : **pas d'ancres, d'alias, de tags, ni de documents multiples** | Parsing simple et sûr ; pas de « Norway problem » (`no` → `false`) : tout est typé par le schéma |
| Valeurs par défaut **omises** | Fichiers courts ; ajouter un réglage = ajouter une ligne |
| **Aucune donnée volatile** : pas de `updatedAt`, ni d'état d'UI, ni de valeur courante | Aucun diff parasite |
| Écriture atomique : fichier temporaire puis `rename` | Pas de fichier tronqué en cas de crash |
| Les clés inconnues sont **conservées** à la réécriture | Compatibilité avec les versions futures et avec les éditions manuelles |

### Identifiants et ordre
- Chaque élément a un `id` **ULID** stable, indépendant du nom et du chemin. Les liens (étapes d'automatisation, `setNextRequest`, exemples) passent par l'id.
- Le nom du fichier est un slug du nom affiché. Renommer dans l'UI = `git mv` + modification du champ `name`.
- L'ordre dans un dossier est donné par une clé **`order` d'indexation fractionnaire** (`a0`, `a0V`, `a1`…). Déplacer un élément ne modifie **que le fichier déplacé**. Sans `order`, l'élément est trié par nom.

## 4. Schémas de base (exemples)

### `ufetch.yaml`
```yaml
format: 1
id: 01JFQ3ZK8Y6V2M4N7P9R0S1T2U
name: Mon API
defaultEnvironment: dev
settings:
  timeoutMs: 30000
  followRedirects: true
```

### `collection/users/get-user.req.yaml`
```yaml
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
  - name: expand
    value: profile
  - name: debug
    value: "true"
    enabled: false
headers:
  - name: Accept
    value: application/json
auth:
  type: inherit
scripts:
  postResponse: |
    pm.test("status 200", () => pm.response.to.have.status(200));
docs: |
  Renvoie un utilisateur. `expand=profile` inclut le profil complet.
```

### Body
```yaml
body:
  type: json            # none | json | xml | text | html | javascript | form | urlencoded | binary
  content: |
    { "name": "{{$randomFullName}}" }
---
body:
  type: form
  fields:
    - name: avatar
      type: file
      src: ./fixtures/avatar.png   # chemin relatif à la collection
    - name: label
      value: profil
---
body:
  type: binary
  src: ./fixtures/payload.bin
```
Les bodies volumineux (plus de 64 Ko, réglable) sont externalisés dans un fichier voisin `get-user.body.json`, référencé par `src`.

### Environnement `environments/dev.yaml`
```yaml
format: 1
id: 01JFQ41...
name: dev
color: green
variables:
  - name: baseUrl
    value: https://dev.api.example.com
  - name: apiKey
    secret: true          # valeur absente du fichier (plan 15)
```

### Exemple enregistré `get-user.examples/200-ok.yaml`
```yaml
format: 1
id: 01JFQ42...
name: 200 OK
request:            # surcharge facultative de la requête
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

## 5. Migrations
- `format: N` est lu ; s'il est inférieur à la version courante, une migration est appliquée **en mémoire**. Le fichier n'est réécrit qu'à sa prochaine modification, pour éviter un commit géant lors d'une mise à jour.
- `ufetch migrate` réécrit toute la collection en un seul commit.
- Fichier d'une version **plus récente** que l'app : lecture seule avec un avertissement, jamais de perte de données.

## 6. `.gitignore` généré
```gitignore
# u-fetch : état local
.ufetch/
*.ufetch-local.*
# sorties des automatisations
exports/
```
L'app vérifie à l'ouverture que `.ufetch/` est bien ignoré et le signale sinon.

## 7. Édition externe et outillage
- Les fichiers peuvent être modifiés dans VS Code ou ailleurs : le watcher recharge l'élément (plan 12). Si l'élément est ouvert **et** modifié dans l'UI, un bandeau propose « recharger / garder la mienne / comparer ».
- Un **JSON Schema** de chaque type de fichier est généré depuis les types Rust (schemars) et publié dans `schemas/*.json`, pour l'autocomplétion dans les IDE (en-tête `# yaml-language-server: $schema=…` optionnel).
- `ufetch fmt` réécrit en forme canonique ; `ufetch fmt --check` sert de contrôle (hooks, CI). En P0, ces deux fonctions existent dans `uf-store` et sont testées ; la commande CLI arrive avec le plan 34.

## Critères d'acceptation
- [x] Aller-retour lecture → écriture **à l'octet près** sur un corpus de fichiers canoniques.
- [x] Clés inconnues conservées ; fichiers d'une version future ouverts en lecture seule.
- [x] Déplacer un élément ne modifie qu'un fichier (clé `order`).
- [ ] 10 000 fichiers chargés en < 500 ms (mesuré par le banc, plan 05).
- [x] JSON Schemas générés et vérifiés par `cargo xtask check` ; le parseur est couvert par `cargo xtask fuzz`.
