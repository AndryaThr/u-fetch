# `ufetch secrets`

Un valor nunca se muestra ni se da como argumento, donde otros programas podrían leerlo. Sin `--from-env`, se lee de la entrada estándar.

`ufetch secrets edit <env>` descifra los secretos de equipo del entorno en un archivo temporal privado y lo abre en `$VISUAL` / `$EDITOR` (o en el editor del sistema). El archivo se elimina al volver del editor; su contenido no se muestra ni se registra. Borre una entrada para quitar ese secreto; un archivo vacío elimina el archivo cifrado. Solo se aceptan variables declaradas `secret: true` en el entorno, con un valor no vacío.

Para scripts y CI, la variable `UFETCH_AGE_IDENTITY` (identidad `AGE-SECRET-KEY-1…`) tiene prioridad sobre la identidad age del llavero.

```bash
ufetch secrets list -c ./shop
ufetch secrets set apiKey -c ./shop -e staging --from-env API_KEY
ufetch secrets edit staging -c ./shop
```

## Opciones

<!-- options -->

### `ufetch secrets list`

Muestra las variables secretas e indica si tienen valor.

**Opciones**

- `-c`, `--collection <collection>`: Colección: una carpeta o un nombre conocido. [.]
- `-e`, `--environment <environment>`: Nombre o identificador del entorno. De forma predeterminada, todos.

### `ufetch secrets set`

Guarda un valor secreto, leído de la entrada estándar.

**Argumentos**

- `name`: Nombre de la variable secreta.

**Opciones**

- `-c`, `--collection <collection>`: Colección: una carpeta o un nombre conocido. [.]
- `-e`, `--environment <environment>`: Nombre o identificador del entorno. De forma predeterminada, el activo.
- `--from-env <from-env>`: Lee el valor de esta variable del sistema.
- `--team`: Usa el archivo cifrado compartido con el equipo.

### `ufetch secrets delete`

Elimina un valor secreto.

**Argumentos**

- `name`: Nombre de la variable secreta.

**Opciones**

- `-c`, `--collection <collection>`: Colección: una carpeta o un nombre conocido. [.]
- `-e`, `--environment <environment>`: Nombre o identificador del entorno. De forma predeterminada, el activo.
- `--team`: Usa el archivo cifrado compartido con el equipo.

### `ufetch secrets edit`

Edita los secretos de equipo de un entorno en su editor.

**Argumentos**

- `environment`: Entorno cuyos secretos de equipo desea editar.

**Opciones**

- `-c`, `--collection <collection>`: Colección: una carpeta o un nombre conocido. [.]

### `ufetch secrets recipients list`

Muestra su clave pública y los destinatarios.

**Opciones**

- `-c`, `--collection <collection>`: Colección: una carpeta o un nombre conocido. [.]

### `ufetch secrets recipients add`

Añade un destinatario y vuelve a cifrar los secretos de equipo.

**Argumentos**

- `name`: Nombre de la persona.
- `public-key`: Clave pública de la persona, que empieza por age1.

**Opciones**

- `-c`, `--collection <collection>`: Colección: una carpeta o un nombre conocido. [.]

### `ufetch secrets recipients remove`

Quita un destinatario y vuelve a cifrar los secretos de equipo.

**Argumentos**

- `public-key`: Clave pública de la persona, que empieza por age1.

**Opciones**

- `-c`, `--collection <collection>`: Colección: una carpeta o un nombre conocido. [.]

<!-- /options -->
