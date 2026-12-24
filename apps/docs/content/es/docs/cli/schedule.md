# `ufetch schedule`

Registra ejecuciones en el planificador del sistema: Programador de tareas en Windows, temporizador systemd de usuario en Linux. Sin demonio propio. Los informes van a `<datos>/schedules/<id>/`.

```bash
ufetch schedule add ./shop --cron "0 2 * * *"
ufetch schedule add ./shop/automations/nightly.auto.yaml --every 15m -e prod
ufetch schedule list
ufetch schedule runs <id>
```

## Opciones

<!-- options -->

### `ufetch schedule add`

Añade una planificación y la registra en el sistema.

**Argumentos**

- `target`: Colección, carpeta o archivo: una ruta o un nombre conocido.

**Opciones**

- `--cron <cron>`: Expresión cron de cinco campos: minuto hora día mes día-semana.
- `--every <every>`: Intervalo: 15m, 1h…
- `-e`, `--environment <environment>`: Entorno que se usará: un nombre, un identificador o un archivo.

### `ufetch schedule list`

Lista las planificaciones registradas.

### `ufetch schedule disable`

Desactiva una planificación.

**Argumentos**

- `id`: Identificador de la planificación.

### `ufetch schedule enable`

Reactiva una planificación.

**Argumentos**

- `id`: Identificador de la planificación.

### `ufetch schedule remove`

Elimina una planificación y su tarea del sistema.

**Argumentos**

- `id`: Identificador de la planificación.

### `ufetch schedule runs`

Lista los informes de una planificación.

**Argumentos**

- `id`: Identificador de la planificación.

<!-- /options -->
