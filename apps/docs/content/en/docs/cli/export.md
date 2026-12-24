# `ufetch export`

Writes the collection for another tool: Postman v2.1, Bruno (`opencollection`), Insomnia v5, Hoppscotch, HTTPie or an `.http` file. Secret values are left out.

Anything the format cannot keep is listed. Some formats use several files: with `--output`, the others are written next to it and never replace an existing file. An environment is exported alone in the Postman format; the other formats write it with the collection.

```bash
ufetch export ./shop -o shop.postman_collection.json
ufetch export ./shop/environments/staging.yaml
ufetch export ./shop --format http-file -o shop.http
```

## Options

<!-- options -->

Exports a collection, a folder or an environment.

**Arguments**

- `target`: Collection, folder or file: a path or a known name. [.]

**Options**

- `--format <postman|opencollection|insomnia-v5|hoppscotch|httpie|http-file|openapi|asyncapi|asyncapi-2>`: Format of the result. [postman]
- `-o`, `--output <output>`: File to write. By default, the result is printed.

<!-- /options -->
