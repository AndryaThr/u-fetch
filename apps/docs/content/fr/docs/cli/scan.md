# `ufetch scan`

Détecte les jetons, clés et mots de passe avant qu’ils n’atteignent git. La commande lit les fichiers indiqués (le dossier courant par défaut) ou les fichiers indexés dans git, affiche chaque détection avec son empreinte et sort avec le code 1 dès qu’un secret est trouvé. La valeur du secret n’est jamais affichée.

```bash
ufetch scan ./shop
ufetch scan --staged
ufetch scan collection --output-format json
```

Un faux positif connu s’exempte par son empreinte dans le manifeste :

```yaml
secretScan:
  allow:
    - 6eb1df844199cb7e2fa1c091fa942d4a9f06860686f013ac2019a2a2fdb3f4eb
```

## Hook git

`ufetch scan --staged` s’utilise dans le hook pre-commit d’une collection pour bloquer un commit :

```sh
#!/bin/sh
ufetch scan --staged
```

Copiez ce script dans `.git/hooks/pre-commit` (ou réglez `core.hooksPath`) et rendez-le exécutable. L’application scanne aussi avant ses propres commits quand `git.scanBeforeCommit` est actif (par défaut). Dans le dépôt u-fetch lui-même, `cargo xtask hooks` installe les hooks du projet.

## Options

<!-- options -->

Détecte les secrets dans des fichiers ou dans l’index git.

**Arguments**

- `paths` : Fichiers ou dossiers à scanner. Par défaut, le dossier courant.

**Options**

- `--staged` : Ne scanner que les fichiers indexés dans git.

<!-- /options -->
