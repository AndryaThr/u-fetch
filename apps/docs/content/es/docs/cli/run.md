# `ufetch run`

Los scripts de una colección solo se ejecutan si los autorizó, en la aplicación o con `ufetch collections trust`. En una tarea de CI, use `--trust`.

Una colección de Postman se ejecuta directamente, sin convertirla. Tras Ctrl+C, `--resume` continúa una automatización donde se detuvo.

```bash
ufetch run ./shop -e staging --reporters cli,junit
ufetch run ./shop/collection/users -d users.csv
ufetch run ./shop/automations/export.auto.yaml --output users.csv
ufetch run catalog.postman_collection.json -e staging.postman_environment.json
```

## Opciones

<!-- options -->

Ejecuta una colección, una carpeta, una solicitud, una automatización o un archivo de Postman.

**Argumentos**

- `target`: Colección, carpeta o archivo: una ruta o un nombre conocido. [.]

**Opciones**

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
- `-n`, `--iterations <iterations>`: Número de iteraciones. De forma predeterminada, una por línea de datos.
- `-d`, `--iteration-data <iteration-data>`: Archivo CSV o JSON con los datos de cada iteración.
- `--delay-request <delay-request>`: Pausa entre dos solicitudes, en milisegundos. [0]
- `--bail`: Se detiene en el primer fallo.
- `-r`, `--reporters <cli|json|junit|html>`: Informes que se generarán, separados por comas. [cli]
- `--reporter-json-export <reporter-json-export>`: Archivo del informe JSON.
- `--reporter-junit-export <reporter-junit-export>`: Archivo del informe JUnit.
- `--reporter-html-export <reporter-html-export>`: Archivo del informe HTML.
- `--report-dir <report-dir>`: Carpeta donde se escriben los informes con fecha y hora.
- `--export-environment <export-environment>`: Escribe el entorno tras la ejecución en un archivo de Postman, sin valores secretos.
- `--input <input>`: Entrada de la automatización: nombre=valor. Repetible.
- `--input-from-env <input-from-env>`: Entrada de la automatización leída de una variable del sistema: nombre=VARIABLE. Repetible.
- `--from-step <from-step>`: Empieza la automatización en este paso.
- `--resume`: Continúa la última ejecución interrumpida de la automatización.
- `-o`, `--output <output>`: Archivo escrito por la automatización, en lugar del que define.
- `--watch`: Vuelve a ejecutar la cible cuando cambia un archivo vigilado o a intervalo fijo.
- `--watch-path <watch-path>`: Carpeta o archivo externo que vigilar además de la colección. Repetible.
- `--interval <interval>`: Intervalo de reejecución del modo watch: 500ms, 10s, 2m…

<!-- /options -->
