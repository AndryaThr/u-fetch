# `ufetch secrets`

Un valor nunca se muestra ni se da como argumento, donde otros programas podrían leerlo. Sin `--from-env`, se lee de la entrada estándar.

```bash
ufetch secrets list -c ./shop
ufetch secrets set apiKey -c ./shop -e staging --from-env API_KEY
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
