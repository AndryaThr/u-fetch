# `ufetch collections`

The same list as in the application. The other commands accept a name of this list instead of a path.

```bash
ufetch collections list
ufetch collections add ./shop
ufetch run Shop
```

## Options

<!-- options -->

### `ufetch collections list`

Lists the known collections.

### `ufetch collections add`

Adds an existing collection to the list.

**Arguments**

- `directory`: Folder of the collection.

### `ufetch collections new`

Creates a collection.

**Arguments**

- `name`: Name of the collection.

**Options**

- `--directory <directory>`: Folder of the collection.

### `ufetch collections clone`

Clones a git repository and adds it to the list.

**Arguments**

- `url`: Address of the git repository.

**Options**

- `--directory <directory>`: Folder of the collection.

### `ufetch collections remove`

Removes a collection from the list.

**Arguments**

- `collection`: Collection: a folder or a known name.

**Options**

- `--delete-files`: Deletes the files too. Refused if work has not been pushed.

### `ufetch collections fav`

Adds a collection to the favorites.

**Arguments**

- `collection`: Collection: a folder or a known name.

### `ufetch collections unfav`

Removes a collection from the favorites.

**Arguments**

- `collection`: Collection: a folder or a known name.

### `ufetch collections trust`

Allows the scripts of a collection to run.

**Arguments**

- `collection`: Collection: a folder or a known name.

### `ufetch collections untrust`

Stops the scripts of a collection from running.

**Arguments**

- `collection`: Collection: a folder or a known name.

### `ufetch collections tag`

Replaces the tags of a collection.

**Arguments**

- `collection`: Collection: a folder or a known name.
- `tags`: New tags. Without any, the tags are removed.

### `ufetch collections export`

Exports the list of collections.

**Options**

- `-o`, `--output <output>`: File to write. By default, the result is printed.

### `ufetch collections import`

Imports a list of collections, cloning the missing ones.

**Arguments**

- `file`: List to import, as written by the export.

**Options**

- `--directory <directory>`: Folder where the missing collections are cloned.

<!-- /options -->
