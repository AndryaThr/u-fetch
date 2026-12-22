# `ufetch import`

Crée une collection, ou ajoute le contenu à une collection existante. Les valeurs secrètes vont dans le trousseau de votre système, jamais dans un fichier.

```bash
ufetch import catalog.postman_collection.json
ufetch import openapi.yaml --into ./shop
```

## Options

<!-- options -->

Importe un fichier ou une adresse dans une collection.

**Arguments**

- `source` : Fichier ou adresse à lire.

**Options**

- `--into <into>` : Ajoute le contenu à cette collection ou à ce dossier.
- `--directory <directory>` : Dossier de la collection.
- `--strict` : Échoue avant d’écrire si un élément ne peut pas être converti exactement.

<!-- /options -->
