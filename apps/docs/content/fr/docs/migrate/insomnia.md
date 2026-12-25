# Venir d’Insomnia

## 1. Exporter depuis Insomnia

Dans Insomnia, exportez le projet ou la collection dans un fichier : au format v5 (YAML), ou v4 (JSON ou YAML).

## 2. Importer

Choisissez **Importer…** et donnez le fichier.

## Ce que vous retrouvez

| Dans Insomnia                              | Dans u-fetch                                |
| ------------------------------------------ | ------------------------------------------- |
| Collection, dossiers, requêtes             | Les mêmes, un fichier par requête           |
| Environnement de base, sous-environnements | Variables de la collection, environnements  |
| `{{ _.baseUrl }}`                          | `{{baseUrl}}`                               |
| Scripts avant et après la réponse          | Les mêmes scripts, avec `dialect: insomnia` |
| Git sync                                   | [Git](../git.md)                            |
| Inso                                       | [`ufetch`](../cli/index.md)                 |

## À vérifier

- Les **balises de gabarit** (`{% … %}`) sont gardées comme du texte et listées dans le rapport. Pour prendre une valeur dans une autre réponse, utilisez un script ou une [automatisation](../automations.md).
- Les **cookies** ne sont pas importés.
- Les **tests unitaires** ne sont pas importés. Le rapport les liste.
- Lisez les scripts, puis choisissez **Approuver les scripts**.
