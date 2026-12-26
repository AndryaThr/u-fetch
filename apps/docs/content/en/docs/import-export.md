---
summary: Bring your requests from another tool, or give them to it. A preview tells what is converted, approximated or left out before anything is written.
next: migrate/postman.md, migrate/insomnia.md, migrate/bruno.md, migrate/soapui.md
---

# Import and export

## Import

Choose **Import…** on the home screen or in a collection. Give a file, an address, or paste a cURL command, JSON or YAML. The format is recognised by itself.

A preview shows the requests, then two lists: **Approximations**, converted but not exactly, and **Not imported**. Nothing is written before you confirm. Secret values go to the keychain, not to the files.

| Tool or format            | Import                         | Export                       |
| ------------------------- | ------------------------------ | ---------------------------- |
| Postman                   | v1, v2.0, v2.1, account export | v2.1                         |
| Insomnia                  | v4, v5                         | v5                           |
| Bruno                     | YAML format (OpenCollection)   | YAML format (OpenCollection) |
| SoapUI                    | simple and composite projects  | no                           |
| Hoppscotch, HTTPie        | yes                            | yes                          |
| Thunder Client, Yaak      | yes                            | no                           |
| Altair, Paw               | yes                            | no                           |
| `.http`, `.rest`          | yes                            | yes                          |
| OpenAPI, Swagger          | 2.0, 3.x                       | yes                          |
| AsyncAPI                  | yes                            | yes                          |
| HAR, cURL, WSDL, `.proto` | yes                            | no                           |
| RAML 1.0, GraphQL schema  | yes                            | no                           |

Guides: [Postman](migrate/postman.md), [Insomnia](migrate/insomnia.md), [Bruno](migrate/bruno.md), [SoapUI](migrate/soapui.md).

## Export

**Export…** in the menu of a collection writes it for another tool and lists what the format cannot keep. Secret values are never exported.

What u-fetch does not use is kept at import, so that a Postman collection exported again loses nothing.

On the command line: [`ufetch import`](cli/import.md), [`ufetch export`](cli/export.md), and [`ufetch convert`](cli/convert.md) to go from one format to another without a collection.
