# `ufetch convert`

Reads any supported format and writes only files: your list of collections and your keychain do not change.

```bash
ufetch convert catalog.postman_collection.json -o ./catalog
ufetch convert openapi.yaml --format postman -o catalog.json
```

## Options

<!-- options -->

Converts a file without adding it to your collections.

**Arguments**

- `source`: File or URL to read.

**Options**

- `--format <ufetch|postman|opencollection|insomnia-v5|hoppscotch|httpie|http-file|openapi|asyncapi|asyncapi-2>`: Format of the result. [ufetch]
- `-o`, `--output <output>`: File or folder to write.
- `--strict`: Fails before writing if something cannot be converted exactly.

<!-- /options -->
