# `ufetch mock`

Sert un mock local de votre API depuis les exemples de vos requêtes, la spécification OpenAPI liée et les règles `mocks/*.mock.yaml`. Seule l'interface de bouclage est utilisée, sauf si `--host` en dit autrement.

```bash
ufetch mock --collection ./shop
ufetch mock --collection ./shop --port 4011
ufetch mock --collection ./shop --record https://api.example.com
```

## Règles

Une règle associe une requête (méthode, chemin avec `:id` ou `{id}`, paramètres, en-têtes, JSONPath du corps) à un exemple, un statut, des en-têtes ou un corps gabarit. `{{request.body.$.name}}`, `{{request.path.id}}` et les générateurs faker (`{{$randomFirstName}}`) sont rendus à chaque requête ; `chaos` ajoute latence, erreurs et coupures.

```yaml
format: 1
id: CREATE_USER
name: Create user
match:
  method: POST
  path: /users/:id
  body: $.name
respond:
  status: 201
  body: '{"id": "{{request.path.id}}", "name": "{{request.body.$.name}}"}'
delayMs: 20
chaos:
  errorRate: 0.05
  errorStatus: 503
```

## Enregistrement

Avec `--record`, le mock se place devant l'API réelle : chaque réponse est écrite comme exemple de la requête correspondante (ou d'une nouvelle requête dans `collection/mocked/`). Relancez-le sans `--record` pour les rejouer.

## Options

<!-- options -->

Sert un mock local depuis les exemples, les specs et les règles de mock.

**Options**

- `-c`, `--collection <collection>` : Collection à servir : un dossier ou un nom connu. [.]
- `--port <port>` : Port du serveur de mock. 0 en choisit un libre. [4011]
- `--host <host>` : Interface d'écoute. Par défaut 127.0.0.1 (local seulement). [127.0.0.1]
- `--record <record>` : API réelle à relayer : chaque réponse est enregistrée comme exemple.

<!-- /options -->
