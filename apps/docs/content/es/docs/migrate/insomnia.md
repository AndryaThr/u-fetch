# Venir de Insomnia

## 1. Exportar desde Insomnia

En Insomnia, exporte el proyecto o la colección a un archivo: en formato v5 (YAML) o v4 (JSON o YAML).

## 2. Importar

Elija **Importar…** e indique el archivo.

## Lo que encontrará

| En Insomnia                                | En u-fetch                                  |
| ------------------------------------------ | ------------------------------------------- |
| Colección, carpetas, solicitudes           | Lo mismo, un archivo por solicitud          |
| Entorno base, subentornos                  | Variables de la colección, entornos         |
| `{{ _.baseUrl }}`                          | `{{baseUrl}}`                               |
| Scripts de antes y después de la respuesta | Los mismos scripts, con `dialect: insomnia` |
| Git sync                                   | [Git](../git.md)                            |
| Inso                                       | [`ufetch`](../cli/index.md)                 |

## Qué comprobar

- Las **etiquetas de plantilla** (`{% … %}`) se conservan como texto y aparecen en el informe. Para tomar un valor de otra respuesta, use un script o una [automatización](../automations.md).
- Las **cookies** no se importan.
- Las **pruebas unitarias** no se importan. El informe las indica.
- Lea los scripts y elija **Aprobar scripts**.
