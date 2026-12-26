---
summary: Traiga sus peticiones de otra herramienta, o llévelas a ella. Una vista previa dice qué se convierte, qué se aproxima y qué se deja fuera antes de escribir nada.
next: migrate/postman.md, migrate/insomnia.md, migrate/bruno.md, migrate/soapui.md
---

# Importar y exportar

## Importar

Elija **Importar…** en la pantalla de inicio o en una colección. Indique un archivo, una dirección, o pegue un comando cURL, JSON o YAML. El formato se reconoce solo.

Una vista previa muestra las solicitudes y luego dos listas: **Aproximaciones**, convertido pero no con exactitud, y **No importado**. No se escribe nada antes de su confirmación. Los valores secretos van al llavero, no a los archivos.

| Herramienta o formato     | Importar                              | Exportar                      |
| ------------------------- | ------------------------------------- | ----------------------------- |
| Postman                   | v1, v2.0, v2.1, exportación de cuenta | v2.1                          |
| Insomnia                  | v4, v5                                | v5                            |
| Bruno                     | formato YAML (OpenCollection)         | formato YAML (OpenCollection) |
| SoapUI                    | proyectos simples y compuestos        | no                            |
| Hoppscotch, HTTPie        | sí                                    | sí                            |
| Thunder Client, Yaak      | sí                                    | no                            |
| Altair, Paw               | sí                                    | no                            |
| `.http`, `.rest`          | sí                                    | sí                            |
| OpenAPI, Swagger          | 2.0, 3.x                              | sí                            |
| AsyncAPI                  | sí                                    | sí                            |
| HAR, cURL, WSDL, `.proto` | sí                                    | no                            |
| RAML 1.0, esquema GraphQL | sí                                    | no                            |

Guías: [Postman](migrate/postman.md), [Insomnia](migrate/insomnia.md), [Bruno](migrate/bruno.md), [SoapUI](migrate/soapui.md).

## Exportar

**Exportar…**, en una colección, la escribe para otra herramienta e indica lo que el formato no puede conservar. Los valores secretos nunca se exportan.

Lo que u-fetch no usa se conserva al importar: una colección de Postman exportada de nuevo no pierde nada.

En la línea de comandos: [`ufetch import`](cli/import.md), [`ufetch export`](cli/export.md) y [`ufetch convert`](cli/convert.md) para pasar de un formato a otro sin crear una colección.
