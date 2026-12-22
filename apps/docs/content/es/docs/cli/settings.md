# `ufetch settings`

Los mismos ajustes que en la aplicación. `--scope collection` cambia los de una colección, compartidos con su equipo.

```bash
ufetch settings list
ufetch settings set requestDefaults.timeoutMs 10000
ufetch settings reset requestDefaults.timeoutMs
```

## Opciones

<!-- options -->

### `ufetch settings list`

Muestra los ajustes aplicados.

**Opciones**

- `--scope <user|collection>`: Sus ajustes o los de la colección. [user]
- `-c`, `--collection <collection>`: Colección: una carpeta o un nombre conocido. [.]

### `ufetch settings get`

Muestra un ajuste.

**Argumentos**

- `key`: Nombre del ajuste, por ejemplo requestDefaults.timeoutMs.

**Opciones**

- `--scope <user|collection>`: Sus ajustes o los de la colección. [user]
- `-c`, `--collection <collection>`: Colección: una carpeta o un nombre conocido. [.]

### `ufetch settings set`

Cambia un ajuste.

**Argumentos**

- `key`: Nombre del ajuste, por ejemplo requestDefaults.timeoutMs.
- `value`: Nuevo valor. Las listas y los objetos se escriben en JSON.

**Opciones**

- `--scope <user|collection>`: Sus ajustes o los de la colección. [user]
- `-c`, `--collection <collection>`: Colección: una carpeta o un nombre conocido. [.]

### `ufetch settings reset`

Vuelve al valor predeterminado.

**Argumentos**

- `key`: Nombre del ajuste, por ejemplo requestDefaults.timeoutMs.

**Opciones**

- `--scope <user|collection>`: Sus ajustes o los de la colección. [user]
- `-c`, `--collection <collection>`: Colección: una carpeta o un nombre conocido. [.]

### `ufetch settings edit`

Abre el archivo de ajustes en su editor.

**Opciones**

- `--scope <user|collection>`: Sus ajustes o los de la colección. [user]
- `-c`, `--collection <collection>`: Colección: una carpeta o un nombre conocido. [.]

### `ufetch settings path`

Muestra la ruta del archivo de ajustes.

**Opciones**

- `--scope <user|collection>`: Sus ajustes o los de la colección. [user]
- `-c`, `--collection <collection>`: Colección: una carpeta o un nombre conocido. [.]

<!-- /options -->
