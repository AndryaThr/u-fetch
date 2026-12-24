# `ufetch plugins`

Gestiona los plugins de este equipo, los mismos que en la aplicación. Vea [Plugins](../plugins.md).

La instalación falla mientras no se concedan todos los accesos pedidos; entonces se muestran las opciones `--grant` que hay que añadir. Instalar no activa nada: active después el plugin en todas partes, o en una sola colección con `-c` (su archivo `ufetch.yaml` guarda la lista).

```bash
ufetch plugins install ./firma --grant network:auth.ejemplo.test
ufetch plugins enable firma -c ./shop
ufetch export ./shop --format plugin:mi-formato --output shop.txt
```

## Opciones

<!-- options -->

### `ufetch plugins list`

Lista los plugins instalados, sus accesos y su estado.

**Opciones**

- `-c`, `--collection <collection>`: Colección cuya activación mostrar.

### `ufetch plugins install`

Instala un plugin desde una carpeta o un archivo ZIP.

**Argumentos**

- `source`: Carpeta del plugin, su plugin.yaml o un archivo ZIP.

**Opciones**

- `--grant <grant>`: Acceso concedido, tal como lo pide el plugin (network:host, files:carpeta, env:NOMBRE). Se puede repetir.

### `ufetch plugins remove`

Desinstala un plugin y elimina sus datos.

**Argumentos**

- `id`: Identificador del plugin.

### `ufetch plugins enable`

Activa un plugin en todas partes o en una colección.

**Argumentos**

- `id`: Identificador del plugin.

**Opciones**

- `-c`, `--collection <collection>`: Colección donde activarlo. Por defecto, en todas partes.

### `ufetch plugins disable`

Desactiva un plugin en todas partes o en una colección.

**Argumentos**

- `id`: Identificador del plugin.

**Opciones**

- `-c`, `--collection <collection>`: Colección donde desactivarlo. Por defecto, en todas partes.

<!-- /options -->
