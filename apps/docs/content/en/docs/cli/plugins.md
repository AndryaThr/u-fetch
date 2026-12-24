# `ufetch plugins`

Manages the plugins of this computer, the same ones as in the application. See [Plugins](../plugins.md).

The installation fails until every requested access is granted; the `--grant` options to add are then listed. Installing activates nothing: then activate the plugin everywhere, or in one collection with `-c` (its `ufetch.yaml` file keeps the list).

```bash
ufetch plugins install ./signature --grant network:auth.example.test
ufetch plugins enable signature -c ./shop
ufetch export ./shop --format plugin:my-format --output shop.txt
```

## Options

<!-- options -->

### `ufetch plugins list`

Lists the installed plugins, their access and their state.

**Options**

- `-c`, `--collection <collection>`: Collection whose activation to show.

### `ufetch plugins install`

Installs a plugin from a folder or a ZIP archive.

**Arguments**

- `source`: Folder of the plugin, its plugin.yaml, or a ZIP archive.

**Options**

- `--grant <grant>`: Granted access, as the plugin asks for it (network:host, files:folder, env:NAME). Can be repeated.

### `ufetch plugins remove`

Uninstalls a plugin and deletes its data.

**Arguments**

- `id`: Identifier of the plugin.

### `ufetch plugins enable`

Activates a plugin everywhere, or in one collection.

**Arguments**

- `id`: Identifier of the plugin.

**Options**

- `-c`, `--collection <collection>`: Collection to activate it in. By default, everywhere.

### `ufetch plugins disable`

Deactivates a plugin everywhere, or in one collection.

**Arguments**

- `id`: Identifier of the plugin.

**Options**

- `-c`, `--collection <collection>`: Collection to deactivate it in. By default, everywhere.

<!-- /options -->
