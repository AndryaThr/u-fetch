# `ufetch convert`

Lit tous les formats pris en charge et n’écrit que des fichiers : la liste de vos collections et votre trousseau ne changent pas.

```bash
ufetch convert catalog.postman_collection.json -o ./catalog
ufetch convert openapi.yaml --format postman -o catalog.json
```

## Options

<!-- options -->

Convertit un fichier sans l’ajouter à vos collections.

**Arguments**

- `source` : Fichier ou adresse à lire.

**Options**

- `--format <ufetch|postman|opencollection|insomnia-v5|hoppscotch|httpie|http-file|openapi|asyncapi|asyncapi-2>` : Format du résultat. [ufetch]
- `-o`, `--output <output>` : Fichier ou dossier à écrire.
- `--strict` : Échoue avant d’écrire si un élément ne peut pas être converti exactement.

<!-- /options -->
