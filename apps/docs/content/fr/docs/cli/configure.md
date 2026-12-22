# `ufetch configure`

Donnez les options de la commande elle-même. Un profil existant est complété. Un argument comme la cible se donne par son nom : `--target ./shop`.

```bash
ufetch configure ci.profile.yaml --command run --environment staging --bail
ufetch configure ci.profile.yaml --iterations 5
ufetch configure --default --command run --reporters cli
```

## Options

<!-- options -->

Écrit un profil avec les options données.

**Arguments**

- `file` : Profil à écrire, en YAML ou en JSON.

**Options**

- `--command <command>` : Commande du profil. Ses options peuvent alors être données ici.
- `--from <from>` : Part d’un profil existant.
- `--default` : Écrit votre profil par défaut, appliqué à toutes les commandes.

<!-- /options -->
