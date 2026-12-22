# `ufetch import`

Creates a collection, or adds the content to an existing one. Secret values go to the keychain of your system, never to a file.

```bash
ufetch import catalog.postman_collection.json
ufetch import openapi.yaml --into ./shop
```

## Options

<!-- options -->

Imports a file or a URL into a collection.

**Arguments**

- `source`: File or URL to read.

**Options**

- `--into <into>`: Adds the content to this collection or folder.
- `--directory <directory>`: Folder of the collection.
- `--strict`: Fails before writing if something cannot be converted exactly.

<!-- /options -->
