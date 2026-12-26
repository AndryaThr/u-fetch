---
summary: Reprenez vos requêtes d’un autre outil, ou donnez-les-lui. Un aperçu dit ce qui est converti, approché ou laissé de côté avant toute écriture.
next: migrate/postman.md, migrate/insomnia.md, migrate/bruno.md, migrate/soapui.md
---

# Import et export

## Importer

Choisissez **Importer…** sur l’écran d’accueil ou dans une collection. Donnez un fichier, une adresse, ou collez une commande cURL, du JSON ou du YAML. Le format est reconnu tout seul.

Un aperçu montre les requêtes, puis deux listes : **Approximations**, converti mais pas exactement, et **Non importé**. Rien n’est écrit avant votre accord. Les valeurs secrètes vont au trousseau, pas dans les fichiers.

| Outil ou format           | Import                           | Export                       |
| ------------------------- | -------------------------------- | ---------------------------- |
| Postman                   | v1, v2.0, v2.1, export de compte | v2.1                         |
| Insomnia                  | v4, v5                           | v5                           |
| Bruno                     | format YAML (OpenCollection)     | format YAML (OpenCollection) |
| SoapUI                    | projets simples et composites    | non                          |
| Hoppscotch, HTTPie        | oui                              | oui                          |
| Thunder Client, Yaak      | oui                              | non                          |
| Altair, Paw               | oui                              | non                          |
| `.http`, `.rest`          | oui                              | oui                          |
| OpenAPI, Swagger          | 2.0, 3.x                         | oui                          |
| AsyncAPI                  | oui                              | oui                          |
| HAR, cURL, WSDL, `.proto` | oui                              | non                          |
| RAML 1.0, schéma GraphQL  | oui                              | non                          |

Guides : [Postman](migrate/postman.md), [Insomnia](migrate/insomnia.md), [Bruno](migrate/bruno.md), [SoapUI](migrate/soapui.md).

## Exporter

**Exporter…**, dans une collection, l’écrit pour un autre outil et liste ce que le format ne peut pas garder. Les valeurs secrètes ne sont jamais exportées.

Ce que u-fetch n’utilise pas est gardé à l’import : une collection Postman exportée de nouveau ne perd rien.

En ligne de commande : [`ufetch import`](cli/import.md), [`ufetch export`](cli/export.md), et [`ufetch convert`](cli/convert.md) pour passer d’un format à un autre sans créer de collection.
