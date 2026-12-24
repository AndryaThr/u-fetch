# `ufetch import`

Crea una colección o añade el contenido a una existente. Los valores secretos van al almacén de claves de su sistema, nunca a un archivo.

```bash
ufetch import catalog.postman_collection.json
ufetch import openapi.yaml --into ./shop
ufetch import postman-account.zip --directory ./apis
```

## Formatos compatibles

Postman (v1, v2.0, v2.1 y exportación de cuenta), Insomnia (v4 y v5), Bruno en formato YAML, Hoppscotch, Thunder Client, HTTPie, archivos `.http` y `.rest`, OpenAPI, Swagger, HAR, RAML 1.0, Paw / RapidAPI (JSON), cURL y esquemas GraphQL.

Para Bruno, indique la carpeta de la colección. Una exportación de cuenta de Postman crea una colección por cada una de las suyas.

Para Paw, indique una exportación JSON: el documento binario `.paw` no se lee. Para RAML, las bibliotecas `uses` y el contenido de los archivos `!include` no se importan; el informe indica lo que falta.

## Opciones

<!-- options -->

Importa un archivo o una dirección en una colección.

**Argumentos**

- `source`: Archivo o dirección que se leerá.

**Opciones**

- `--into <into>`: Añade el contenido a esta colección o carpeta.
- `--directory <directory>`: Carpeta de la colección.
- `--strict`: Falla antes de escribir si algo no se puede convertir con exactitud.
- `--fetch-schemas`: Descarga los esquemas que cita el WSDL, sin listarlos antes.

<!-- /options -->
