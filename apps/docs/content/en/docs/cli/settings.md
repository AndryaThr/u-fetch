# `ufetch settings`

The same settings as in the application. `--scope collection` changes those of a collection, shared with your team.

```bash
ufetch settings list
ufetch settings set requestDefaults.timeoutMs 10000
ufetch settings reset requestDefaults.timeoutMs
```

## Options

<!-- options -->

### `ufetch settings list`

Lists the settings in effect.

**Options**

- `--scope <user|collection>`: Your own settings, or those of the collection. [user]
- `-c`, `--collection <collection>`: Collection: a folder or a known name. [.]

### `ufetch settings get`

Prints one setting.

**Arguments**

- `key`: Name of the setting, such as requestDefaults.timeoutMs.

**Options**

- `--scope <user|collection>`: Your own settings, or those of the collection. [user]
- `-c`, `--collection <collection>`: Collection: a folder or a known name. [.]

### `ufetch settings set`

Changes one setting.

**Arguments**

- `key`: Name of the setting, such as requestDefaults.timeoutMs.
- `value`: New value. Lists and objects are written in JSON.

**Options**

- `--scope <user|collection>`: Your own settings, or those of the collection. [user]
- `-c`, `--collection <collection>`: Collection: a folder or a known name. [.]

### `ufetch settings reset`

Goes back to the default value.

**Arguments**

- `key`: Name of the setting, such as requestDefaults.timeoutMs.

**Options**

- `--scope <user|collection>`: Your own settings, or those of the collection. [user]
- `-c`, `--collection <collection>`: Collection: a folder or a known name. [.]

### `ufetch settings edit`

Opens the settings file in your editor.

**Options**

- `--scope <user|collection>`: Your own settings, or those of the collection. [user]
- `-c`, `--collection <collection>`: Collection: a folder or a known name. [.]

### `ufetch settings path`

Prints the path of the settings file.

**Options**

- `--scope <user|collection>`: Your own settings, or those of the collection. [user]
- `-c`, `--collection <collection>`: Collection: a folder or a known name. [.]

<!-- /options -->
