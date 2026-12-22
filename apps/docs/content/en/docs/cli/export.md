# `ufetch export`

Writes a Postman v2.1 file. Secret values are left out.

```bash
ufetch export ./shop -o shop.postman_collection.json
ufetch export ./shop/environments/staging.yaml
```

## Options

<!-- options -->

Exports a collection, a folder or an environment.

**Arguments**

- `target`: Collection, folder or file: a path or a known name. [.]

**Options**

- `--format <postman>`: Format of the result. [postman]
- `-o`, `--output <output>`: File to write. By default, the result is printed.

<!-- /options -->
