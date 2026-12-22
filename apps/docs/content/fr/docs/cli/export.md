# `ufetch export`

Écrit un fichier Postman v2.1. Les valeurs secrètes n’y sont pas.

```bash
ufetch export ./shop -o shop.postman_collection.json
ufetch export ./shop/environments/staging.yaml
```

## Options

<!-- options -->

Exporte une collection, un dossier ou un environnement.

**Arguments**

- `target` : Collection, dossier ou fichier : un chemin ou un nom connu. [.]

**Options**

- `--format <postman>` : Format du résultat. [postman]
- `-o`, `--output <output>` : Fichier à écrire. Par défaut, le résultat est affiché.

<!-- /options -->
