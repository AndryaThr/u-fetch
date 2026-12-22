# `ufetch collections`

La misma lista que en la aplicación. Los demás comandos aceptan un nombre de esta lista en lugar de una ruta.

```bash
ufetch collections list
ufetch collections add ./shop
ufetch run Shop
```

## Opciones

<!-- options -->

### `ufetch collections list`

Muestra las colecciones conocidas.

### `ufetch collections add`

Añade una colección existente a la lista.

**Argumentos**

- `directory`: Carpeta de la colección.

### `ufetch collections new`

Crea una colección.

**Argumentos**

- `name`: Nombre de la colección.

**Opciones**

- `--directory <directory>`: Carpeta de la colección.

### `ufetch collections clone`

Clona un repositorio git y lo añade a la lista.

**Argumentos**

- `url`: Dirección del repositorio git.

**Opciones**

- `--directory <directory>`: Carpeta de la colección.

### `ufetch collections remove`

Quita una colección de la lista.

**Argumentos**

- `collection`: Colección: una carpeta o un nombre conocido.

**Opciones**

- `--delete-files`: Elimina también los archivos. Se rechaza si hay trabajo sin enviar.

### `ufetch collections fav`

Añade una colección a los favoritos.

**Argumentos**

- `collection`: Colección: una carpeta o un nombre conocido.

### `ufetch collections unfav`

Quita una colección de los favoritos.

**Argumentos**

- `collection`: Colección: una carpeta o un nombre conocido.

### `ufetch collections trust`

Autoriza los scripts de una colección.

**Argumentos**

- `collection`: Colección: una carpeta o un nombre conocido.

### `ufetch collections untrust`

Deja de autorizar los scripts de una colección.

**Argumentos**

- `collection`: Colección: una carpeta o un nombre conocido.

### `ufetch collections tag`

Sustituye las etiquetas de una colección.

**Argumentos**

- `collection`: Colección: una carpeta o un nombre conocido.
- `tags`: Nuevas etiquetas. Sin ninguna, se quitan las etiquetas.

### `ufetch collections export`

Exporta la lista de colecciones.

**Opciones**

- `-o`, `--output <output>`: Archivo que se escribirá. De forma predeterminada, se muestra el resultado.

### `ufetch collections import`

Importa una lista de colecciones y clona las que faltan.

**Argumentos**

- `file`: Lista que se importará, tal como la escribe la exportación.

**Opciones**

- `--directory <directory>`: Carpeta donde se clonan las colecciones que faltan.

<!-- /options -->
