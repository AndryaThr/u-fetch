# `ufetch send`

El cuerpo va a la salida estándar; el estado y las pruebas, a la salida de error. Por eso `ufetch send users/list | jq .` funciona.

Un estado 404 o 500 sigue siendo una respuesta: el comando solo falla si la solicitud no se puede enviar, o si falla una prueba o un script.

```bash
ufetch send users/list -c ./shop -e staging
ufetch send users/list -H "Accept: text/csv" -o users.csv
```

## Opciones

<!-- options -->

Envía una solicitud y muestra su respuesta.

**Argumentos**

- `request`: Solicitud que se enviará: identificador, nombre, ruta en la colección o archivo.

**Opciones**

- `-c`, `--collection <collection>`: Colección de la solicitud: una carpeta o un nombre conocido. De forma predeterminada, la de la carpeta actual.
- `-e`, `--environment <environment>`: Entorno que se usará: un nombre, un identificador o un archivo.
- `-g`, `--globals <globals>`: Archivo de variables globales.
- `--env-var <env-var>`: Define una variable de entorno de la solicitud: nombre=valor. Repetible.
- `--env-var-from-env <env-var-from-env>`: Define una variable secreta desde una variable del sistema: nombre=VARIABLE. Repetible.
- `--global-var <global-var>`: Define una variable global: nombre=valor. Repetible.
- `--timeout-request <timeout-request>`: Duración máxima de una solicitud, en milisegundos.
- `-k`, `--insecure`: No comprueba los certificados TLS.
- `--trust`: Autoriza los scripts solo para esta ejecución.
- `--persist-variables`: Guarda las variables modificadas por los scripts.
- `--update-snapshots`: Sustituye los snapshots en lugar de compararlos.
- `-H`, `--header <header>`: Añade o sustituye una cabecera: «Nombre: valor». Repetible.
- `-i`, `--include`: Muestra también las cabeceras de la respuesta.
- `-o`, `--output <output>`: Escribe el cuerpo de la respuesta en un archivo.
- `--duration <duration>`: Termina una sesión en tiempo real tras este tiempo (500ms, 10s, 2m).
- `--messages <messages>`: Termina una sesión en tiempo real tras este número de mensajes recibidos.

<!-- /options -->
