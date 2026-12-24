# `ufetch import`

Creates a collection, or adds the content to an existing one. Secret values go to the keychain of your system, never to a file.

```bash
ufetch import catalog.postman_collection.json
ufetch import openapi.yaml --into ./shop
ufetch import postman-account.zip --directory ./apis
```

## Supported formats

Postman (v1, v2.0, v2.1 and account exports), Insomnia (v4 and v5), Bruno in YAML format, Hoppscotch, Thunder Client, HTTPie, `.http` and `.rest` files, OpenAPI, Swagger, HAR, RAML 1.0, Paw / RapidAPI (JSON), cURL and GraphQL schemas.

For Bruno, give the folder of the collection. A Postman account export creates one collection for each of its own.

For Paw, give a JSON export: the binary `.paw` document is not read. For RAML, `uses` libraries and the content of `!include` files are not imported; the report lists what was left out.

## Options

<!-- options -->

Imports a file or a URL into a collection.

**Arguments**

- `source`: File or URL to read.

**Options**

- `--into <into>`: Adds the content to this collection or folder.
- `--directory <directory>`: Folder of the collection.
- `--strict`: Fails before writing if something cannot be converted exactly.
- `--fetch-schemas`: Downloads the schemas that the WSDL cites, without listing them first.

<!-- /options -->
