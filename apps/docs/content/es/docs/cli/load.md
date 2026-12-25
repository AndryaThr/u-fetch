# `ufetch load`

Envía la misma solicitud, o un escenario completo, con varios usuarios virtuales, y luego da la tasa, los fallos y las latencias.

```bash
ufetch load collection/users/list.req.yaml --vus 50 --duration 30s
ufetch load https://api.example.com/health --rate 200 --duration 1m
ufetch load loads/peak.load.yaml --reporter-html-export out/peak.html
```

El objetivo es una solicitud, una carpeta (sus solicitudes HTTP en orden), una automatización, una solicitud WebSocket o SSE, un archivo `*.load.yaml` o una URL.

## Ritmo

- `--vus`: cada usuario virtual repite el escenario y espera su respuesta antes de seguir.
- `--rate`: las solicitudes salen a este ritmo, aunque las respuestas tarden. `--vus` es entonces el número máximo de escenarios en curso; un inicio sin usuario libre se descarta y se cuenta.
- `--stage`: el objetivo cambia de forma regular durante la etapa. `--stage 30s:50 --stage 1m:50 --stage 10s:0` sube a 50, se mantiene un minuto y luego baja.

Sin `--duration`, `--iterations` ni `--stage`, la prueba dura 10 segundos.

## Éxito y fallo

Una respuesta es un fallo si falla una de sus pruebas. Sin pruebas, un estado 400 o superior es un fallo. El comando termina con el código 1 si se supera un límite; sin `--max-error-rate`, no se acepta ningún fallo.

## Comparar dos versiones

```bash
ufetch load loads/peak.load.yaml --label main --reporter-json-export main.json
ufetch load loads/peak.load.yaml --label feature --compare main.json --tolerance 15
```

Una latencia que sube o una tasa que baja más allá de la tolerancia hace fallar el comando. Para comparar dos informes ya escritos sin enviar nada: `ufetch load feature.json --compare main.json`.

## Exportación k6

`--export-k6 script.js` escribe un script de [k6](https://k6.io) que envía las mismas solicitudes al mismo ritmo. Los secretos no se incluyen: el script los lee de variables indicadas al principio. Los scripts, las pruebas y los valores generados no se trasladan.

## Opciones

<!-- options -->

Ejecuta una prueba de carga sobre una solicitud, una carpeta, una automatización o una URL.

**Argumentos**

- `target`: Solicitud, carpeta, automatización, archivo *.load.yaml o URL. Un informe JSON se vuelve a leer sin enviar nada.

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
- `-u`, `--vus <vus>`: Usuarios virtuales que trabajan al mismo tiempo.
- `-d`, `--duration <duration>`: Duración de la prueba: 30s, 5m, 1h.
- `-n`, `--iterations <iterations>`: Número de pasadas completas del escenario, repartidas entre los usuarios virtuales.
- `-r`, `--rate <rate>`: Solicitudes que se inician por segundo, sean cuales sean los tiempos de respuesta.
- `-s`, `--stage <stage>`: Etapa de la rampa, como duración:objetivo (30s:50). Repítala para encadenar etapas. El objetivo es un número de usuarios virtuales, o una tasa con --rate.
- `--threads <threads>`: Hilos de envío. Por defecto, uno por núcleo.
- `--max-error-rate <max-error-rate>`: Tasa de fallos aceptada, en porcentaje. 0 por defecto.
- `--max-p50 <max-p50>`: Latencia p50 aceptada, en milisegundos.
- `--max-p90 <max-p90>`: Latencia p90 aceptada, en milisegundos.
- `--max-p99 <max-p99>`: Latencia p99 aceptada, en milisegundos.
- `--min-rps <min-rps>`: Tasa mínima aceptada, en solicitudes por segundo.
- `--label <label>`: Nombre de la versión medida (rama, etiqueta…), guardado en el informe.
- `--reporter-json-export <reporter-json-export>`: Archivo donde escribir el informe JSON.
- `--reporter-html-export <reporter-html-export>`: Archivo donde escribir el informe HTML.
- `--compare <compare>`: Informe JSON con el que comparar el resultado. Una regresión hace fallar el comando.
- `--tolerance <tolerance>`: Diferencia aceptada al comparar, en porcentaje. [10]
- `--export-k6 <export-k6>`: Escribe la prueba como script de k6 en este archivo, sin enviar nada.

<!-- /options -->
