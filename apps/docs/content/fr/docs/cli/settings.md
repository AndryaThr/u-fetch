# `ufetch settings`

Les mêmes paramètres que dans l’application. `--scope collection` modifie ceux d’une collection, partagés avec votre équipe.

```bash
ufetch settings list
ufetch settings set requestDefaults.timeoutMs 10000
ufetch settings reset requestDefaults.timeoutMs
```

## Options

<!-- options -->

### `ufetch settings list`

Liste les paramètres appliqués.

**Options**

- `--scope <user|collection>` : Vos paramètres, ou ceux de la collection. [user]
- `-c`, `--collection <collection>` : Collection : un dossier ou un nom connu. [.]

### `ufetch settings get`

Affiche un paramètre.

**Arguments**

- `key` : Nom du paramètre, par exemple requestDefaults.timeoutMs.

**Options**

- `--scope <user|collection>` : Vos paramètres, ou ceux de la collection. [user]
- `-c`, `--collection <collection>` : Collection : un dossier ou un nom connu. [.]

### `ufetch settings set`

Modifie un paramètre.

**Arguments**

- `key` : Nom du paramètre, par exemple requestDefaults.timeoutMs.
- `value` : Nouvelle valeur. Les listes et les objets s’écrivent en JSON.

**Options**

- `--scope <user|collection>` : Vos paramètres, ou ceux de la collection. [user]
- `-c`, `--collection <collection>` : Collection : un dossier ou un nom connu. [.]

### `ufetch settings reset`

Revient à la valeur par défaut.

**Arguments**

- `key` : Nom du paramètre, par exemple requestDefaults.timeoutMs.

**Options**

- `--scope <user|collection>` : Vos paramètres, ou ceux de la collection. [user]
- `-c`, `--collection <collection>` : Collection : un dossier ou un nom connu. [.]

### `ufetch settings edit`

Ouvre le fichier de paramètres dans votre éditeur.

**Options**

- `--scope <user|collection>` : Vos paramètres, ou ceux de la collection. [user]
- `-c`, `--collection <collection>` : Collection : un dossier ou un nom connu. [.]

### `ufetch settings path`

Affiche le chemin du fichier de paramètres.

**Options**

- `--scope <user|collection>` : Vos paramètres, ou ceux de la collection. [user]
- `-c`, `--collection <collection>` : Collection : un dossier ou un nom connu. [.]

<!-- /options -->
