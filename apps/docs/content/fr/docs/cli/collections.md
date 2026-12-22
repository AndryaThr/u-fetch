# `ufetch collections`

La même liste que dans l’application. Les autres commandes acceptent un nom de cette liste à la place d’un chemin.

```bash
ufetch collections list
ufetch collections add ./shop
ufetch run Shop
```

## Options

<!-- options -->

### `ufetch collections list`

Liste les collections connues.

### `ufetch collections add`

Ajoute une collection existante à la liste.

**Arguments**

- `directory` : Dossier de la collection.

### `ufetch collections new`

Crée une collection.

**Arguments**

- `name` : Nom de la collection.

**Options**

- `--directory <directory>` : Dossier de la collection.

### `ufetch collections clone`

Clone un dépôt git et l’ajoute à la liste.

**Arguments**

- `url` : Adresse du dépôt git.

**Options**

- `--directory <directory>` : Dossier de la collection.

### `ufetch collections remove`

Retire une collection de la liste.

**Arguments**

- `collection` : Collection : un dossier ou un nom connu.

**Options**

- `--delete-files` : Supprime aussi les fichiers. Refusé si du travail n’a pas été poussé.

### `ufetch collections fav`

Ajoute une collection aux favoris.

**Arguments**

- `collection` : Collection : un dossier ou un nom connu.

### `ufetch collections unfav`

Retire une collection des favoris.

**Arguments**

- `collection` : Collection : un dossier ou un nom connu.

### `ufetch collections trust`

Autorise les scripts d’une collection.

**Arguments**

- `collection` : Collection : un dossier ou un nom connu.

### `ufetch collections untrust`

N’autorise plus les scripts d’une collection.

**Arguments**

- `collection` : Collection : un dossier ou un nom connu.

### `ufetch collections tag`

Remplace les étiquettes d’une collection.

**Arguments**

- `collection` : Collection : un dossier ou un nom connu.
- `tags` : Nouvelles étiquettes. Sans aucune, les étiquettes sont retirées.

### `ufetch collections export`

Exporte la liste des collections.

**Options**

- `-o`, `--output <output>` : Fichier à écrire. Par défaut, le résultat est affiché.

### `ufetch collections import`

Importe une liste de collections et clone celles qui manquent.

**Arguments**

- `file` : Liste à importer, telle que l’export l’écrit.

**Options**

- `--directory <directory>` : Dossier où cloner les collections manquantes.

<!-- /options -->
