# `ufetch export`

Escribe un archivo Postman v2.1. Los valores secretos no se incluyen.

```bash
ufetch export ./shop -o shop.postman_collection.json
ufetch export ./shop/environments/staging.yaml
```

## Opciones

<!-- options -->

Exporta una colección, una carpeta o un entorno.

**Argumentos**

- `target`: Colección, carpeta o archivo: una ruta o un nombre conocido. [.]

**Opciones**

- `--format <postman>`: Formato del resultado. [postman]
- `-o`, `--output <output>`: Archivo que se escribirá. De forma predeterminada, se muestra el resultado.

<!-- /options -->
