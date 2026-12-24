# `ufetch plugins`

Gère les plugins de cet ordinateur, les mêmes que ceux de l’application. Voir [Plugins](../plugins.md).

L’installation échoue tant que tous les accès demandés ne sont pas accordés ; la liste des options `--grant` à ajouter est alors affichée. Installer n’active rien : activez ensuite le plugin partout, ou dans une seule collection avec `-c` (le fichier `ufetch.yaml` en garde la liste).

```bash
ufetch plugins install ./signature --grant network:auth.exemple.test
ufetch plugins enable signature -c ./shop
ufetch export ./shop --format plugin:mon-format --output shop.txt
```

## Options

<!-- options -->

### `ufetch plugins list`

Liste les plugins installés, leurs accès et leur état.

**Options**

- `-c`, `--collection <collection>` : Collection dont montrer l’activation.

### `ufetch plugins install`

Installe un plugin depuis un dossier ou une archive ZIP.

**Arguments**

- `source` : Dossier du plugin, son plugin.yaml, ou une archive ZIP.

**Options**

- `--grant <grant>` : Accès accordé, tel que le plugin le demande (network:hôte, files:dossier, env:NOM). À répéter.

### `ufetch plugins remove`

Désinstalle un plugin et supprime ses données.

**Arguments**

- `id` : Identifiant du plugin.

### `ufetch plugins enable`

Active un plugin partout, ou dans une collection.

**Arguments**

- `id` : Identifiant du plugin.

**Options**

- `-c`, `--collection <collection>` : Collection où l’activer. Par défaut, partout.

### `ufetch plugins disable`

Désactive un plugin partout, ou dans une collection.

**Arguments**

- `id` : Identifiant du plugin.

**Options**

- `-c`, `--collection <collection>` : Collection où le désactiver. Par défaut, partout.

<!-- /options -->
