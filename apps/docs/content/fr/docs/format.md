---
summary: Une collection est un dossier de fichiers YAML que vous pouvez lire, modifier et comparer. Le format 1 est gelé : vos fichiers resteront lisibles.
next: format-reference.md, git.md, cli/fmt.md
---

# Format de fichiers

Cette page spécifie la version 1 du format d’une collection. La [référence du format](format-reference.md) donne tous les champs ; les mêmes définitions sont publiées en JSON Schemas.

## Compatibilité

Le format 1 est gelé.

- **Un fichier au format 1 reste lisible** par toutes les versions suivantes de u-fetch.
- **Dans le format 1, on ne fait qu’ajouter** : un champ facultatif, une valeur, un type de fichier. Un champ n’est jamais retiré, renommé, ni chargé d’un autre sens.
- **Les champs inconnus sont conservés.** Une version plus ancienne qui réécrit un fichier garde les champs qu’elle ne connaît pas, à la fin de leur bloc.
- **Un changement qui romprait ces règles donne un format 2.** Une version qui ne connaît pas un format ouvre ses fichiers en lecture seule et le dit : elle ne les abîme jamais.
- Un format ultérieur viendra avec une conversion : [`ufetch migrate`](cli/migrate.md).

## Arborescence

```text
mon-api/                         une collection
├── ufetch.yaml                  manifeste
├── .gitignore                   exclut .ufetch/ et exports/
├── collection/
│   ├── _folder.yaml             réglages, variables et authentification de la collection
│   └── users/
│       ├── _folder.yaml
│       ├── get-user.req.yaml
│       ├── get-user.body.json   corps de plus de 64 Ko
│       ├── get-user.examples/200-ok.yaml
│       └── get-user.snapshots/reference.yaml
├── environments/
│   ├── staging.yaml
│   └── staging.secrets.age      secrets d’équipe, chiffrés
├── automations/*.auto.yaml
├── mocks/*.mock.yaml
├── loads/*.load.yaml
├── notes/*.note.yaml            notes de l’équipe
├── scripts/lib/*.js             scripts partagés
├── specs/                       OpenAPI, WSDL, schémas GraphQL
├── exports/                     résultats des automatisations, non committés
└── .ufetch/                     état local, jamais committé
```

Le type d’un fichier est donné par sa place et son extension, jamais par son contenu.

## YAML

Un fichier est un sous-ensemble strict de YAML 1.2, en UTF-8 :

- Un seul document, dont la racine est une table.
- Ni ancre, ni alias, ni tag, ni clé en double : ce sont des erreurs.
- Un scalaire n’a pas de type à lui ; c’est le champ qui décide. `no` est le texte `no`, jamais `false`.

## Forme canonique

u-fetch écrit toujours un fichier de la même façon, pour que Git ne montre que de vrais changements. [`ufetch fmt`](cli/fmt.md) met n’importe quel fichier sous cette forme.

- Les lignes finissent par LF, le fichier par un retour à la ligne, et l’indentation est de 2 espaces.
- Les clés suivent l’ordre de la [référence](format-reference.md), jamais l’alphabet.
- Un texte de plusieurs lignes est un bloc `|`. Un autre texte est écrit nu quand c’est sans danger, sinon entre guillemets doubles.
- Une valeur par défaut n’est pas écrite.
- Les commentaires en tête de fichier sont conservés. Les autres sont perdus quand l’application réécrit le fichier.
- Un fichier ne contient jamais une date, un résultat ou un état de l’écran.

## Champs communs

| Champ    | Règle                                                                                                                         |
| -------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `format` | `1`                                                                                                                           |
| `id`     | Un [ULID](https://github.com/ulid/spec), choisi à la création et jamais changé. Les liens passent par lui, pas par le chemin. |
| `name`   | Le nom affiché. Le nom du fichier en découle.                                                                                 |
| `order`  | La place parmi les voisins : un texte comparé caractère par caractère. Sans lui, les éléments suivent leur nom.               |

Déplacer un élément ne change que son propre `order` : on peut toujours créer une clé entre deux autres.

## Fichiers à côté des requêtes

Un chemin écrit dans un fichier, comme `src: ./collection/users/avatar.png`, part de la racine de la collection. Il ne peut pas en sortir.

## Secrets

Une variable avec `secret: true` n’a pas de `value` dans le fichier. Un programme qui en trouve une ne doit pas la réécrire.

`environments/<nom>.secrets.age` est une table YAML de noms et de valeurs, chiffrée avec [age](https://age-encryption.org) pour les `recipients` de `ufetch.yaml`.

## Notes d’équipe

Une note est un fichier, `notes/<ulid>.note.yaml` : deux personnes qui écrivent en même temps n’ont pas de conflit. Une réponse est une note avec `replyTo`.

- `item` est l’`id` de l’élément visé ; sans lui, la note parle de toute la collection.
- `field` précise un champ, comme `url`, `body` ou `headers[Accept]`.
- `text` est du markdown. Un lien vers `#item:<id>` cite un élément et suit ses renommages.
- L’auteur et la date ne sont pas dans le fichier : ils viennent de Git.

## Schémas

Chaque type de fichier a un JSON Schema, à une adresse stable : `https://u-fetch.herilanto.com/schemas/request.schema.json`. Pour avoir la complétion dans un éditeur, commencez le fichier par :

```yaml
# yaml-language-server: $schema=https://u-fetch.herilanto.com/schemas/request.schema.json
```
