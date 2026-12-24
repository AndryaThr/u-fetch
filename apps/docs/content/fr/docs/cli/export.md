# `ufetch export`

Écrit la collection pour un autre outil : Postman v2.1, Bruno (`opencollection`), Insomnia v5, Hoppscotch, HTTPie ou un fichier `.http`. Les valeurs secrètes n’y sont pas.

Ce que le format ne garde pas est affiché. Certains formats ont plusieurs fichiers : avec `--output`, les autres sont écrits à côté, sans remplacer de fichier existant. Un environnement s’exporte seul au format Postman ; les autres formats l’écrivent avec la collection.

```bash
ufetch export ./shop -o shop.postman_collection.json
ufetch export ./shop/environments/staging.yaml
ufetch export ./shop --format http-file -o shop.http
```

## Options

<!-- options -->

Exporte une collection, un dossier ou un environnement.

**Arguments**

- `target` : Collection, dossier ou fichier : un chemin ou un nom connu. [.]

**Options**

- `--format <postman|opencollection|insomnia-v5|hoppscotch|httpie|http-file|openapi|asyncapi|asyncapi-2>` : Format du résultat. [postman]
- `-o`, `--output <output>` : Fichier à écrire. Par défaut, le résultat est affiché.

<!-- /options -->
