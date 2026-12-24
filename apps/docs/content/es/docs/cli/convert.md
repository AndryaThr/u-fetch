# `ufetch convert`

Lee cualquier formato compatible y solo escribe archivos: su lista de colecciones y su almacén de claves no cambian.

```bash
ufetch convert catalog.postman_collection.json -o ./catalog
ufetch convert openapi.yaml --format postman -o catalog.json
```

## Opciones

<!-- options -->

Convierte un archivo sin añadirlo a sus colecciones.

**Argumentos**

- `source`: Archivo o dirección que se leerá.

**Opciones**

- `--format <ufetch|postman|opencollection|insomnia-v5|hoppscotch|httpie|http-file|openapi|asyncapi|asyncapi-2>`: Formato del resultado. [ufetch]
- `-o`, `--output <output>`: Archivo o carpeta que se escribirá.
- `--strict`: Falla antes de escribir si algo no se puede convertir con exactitud.

<!-- /options -->
