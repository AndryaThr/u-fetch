# Move from Insomnia

## 1. Export from Insomnia

In Insomnia, export the project or the collection as a file: the v5 format (YAML), or the v4 format (JSON or YAML).

## 2. Import

Choose **Import…** and give the file.

## What you find again

| In Insomnia                            | In u-fetch                                 |
| -------------------------------------- | ------------------------------------------ |
| Collection, folders, requests          | The same, one file per request             |
| Base environment, sub-environments     | Collection variables, environments         |
| `{{ _.baseUrl }}`                      | `{{baseUrl}}`                              |
| Pre-request and after-response scripts | The same scripts, with `dialect: insomnia` |
| Git sync                               | [Git](../git.md)                           |
| Inso                                   | [`ufetch`](../cli/index.md)                |

## What to check

- **Template tags** (`{% … %}`) are kept as text and listed in the report. To take a value from another response, use a script or an [automation](../automations.md).
- **Cookies** are not imported.
- **Unit tests** are not imported. The report lists them.
- Read the scripts, then choose **Approve scripts**.
