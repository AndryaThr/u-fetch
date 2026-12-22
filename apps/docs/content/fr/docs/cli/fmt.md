# `ufetch fmt`

Ordonne les clés et aligne les fichiers, comme l’application quand elle enregistre. `--check` convient à une tâche de CI ou à un hook git.

```bash
ufetch fmt ./shop
ufetch fmt ./shop --check
```

## Options

<!-- options -->

Réécrit les fichiers d’une collection dans leur forme standard.

**Arguments**

- `target` : Collection, dossier ou fichier : un chemin ou un nom connu. [.]

**Options**

- `--check` : Ne modifie rien et échoue si un fichier n’est pas dans sa forme standard.

<!-- /options -->
