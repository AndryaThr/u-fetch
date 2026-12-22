# `ufetch import`

Crea una colección o añade el contenido a una existente. Los valores secretos van al almacén de claves de su sistema, nunca a un archivo.

```bash
ufetch import catalog.postman_collection.json
ufetch import openapi.yaml --into ./shop
```

## Opciones

<!-- options -->

Importa un archivo o una dirección en una colección.

**Argumentos**

- `source`: Archivo o dirección que se leerá.

**Opciones**

- `--into <into>`: Añade el contenido a esta colección o carpeta.
- `--directory <directory>`: Carpeta de la colección.
- `--strict`: Falla antes de escribir si algo no se puede convertir con exactitud.

<!-- /options -->
