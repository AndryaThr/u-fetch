# `ufetch import`

Crée une collection, ou ajoute le contenu à une collection existante. Les valeurs secrètes vont dans le trousseau de votre système, jamais dans un fichier.

```bash
ufetch import catalog.postman_collection.json
ufetch import openapi.yaml --into ./shop
ufetch import postman-account.zip --directory ./apis
```

## Formats lus

Postman (v1, v2.0, v2.1 et export de compte), Insomnia (v4 et v5), Bruno au format YAML, Hoppscotch, Thunder Client, HTTPie, fichiers `.http` et `.rest`, OpenAPI, Swagger, HAR, cURL et schémas GraphQL.

Pour Bruno, donnez le dossier de la collection. Un export de compte Postman crée une collection pour chacune des siennes.

## Options

<!-- options -->

Importe un fichier ou une adresse dans une collection.

**Arguments**

- `source` : Fichier ou adresse à lire.

**Options**

- `--into <into>` : Ajoute le contenu à cette collection ou à ce dossier.
- `--directory <directory>` : Dossier de la collection.
- `--strict` : Échoue avant d’écrire si un élément ne peut pas être converti exactement.
- `--fetch-schemas` : Télécharge les schémas que cite le WSDL, sans les lister avant.

<!-- /options -->
