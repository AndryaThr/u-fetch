# `ufetch export`

Escribe la colección para otra herramienta: Postman v2.1, Bruno (`opencollection`), Insomnia v5, Hoppscotch, HTTPie o un archivo `.http`. Los valores secretos no se incluyen.

Se muestra lo que el formato no puede conservar. Algunos formatos tienen varios archivos: con `--output`, los demás se escriben al lado, sin reemplazar ningún archivo existente. Un entorno se exporta por separado en formato Postman; los demás formatos lo escriben con la colección.

```bash
ufetch export ./shop -o shop.postman_collection.json
ufetch export ./shop/environments/staging.yaml
ufetch export ./shop --format http-file -o shop.http
```

## Opciones

<!-- options -->

Exporta una colección, una carpeta o un entorno.

**Argumentos**

- `target`: Colección, carpeta o archivo: una ruta o un nombre conocido. [.]

**Opciones**

- `--format <postman|opencollection|insomnia-v5|hoppscotch|httpie|http-file|openapi|asyncapi|asyncapi-2>`: Formato del resultado. [postman]
- `-o`, `--output <output>`: Archivo que se escribirá. De forma predeterminada, se muestra el resultado.

<!-- /options -->
