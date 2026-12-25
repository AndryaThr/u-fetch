# Venir de Bruno

Bruno garde aussi ses collections dans des fichiers. u-fetch lit son format YAML, OpenCollection.

## 1. Préparer la collection

Si votre collection a des fichiers `.bru`, convertissez-la au format YAML dans Bruno, ou exportez-la en fichier OpenCollection. Les fichiers `.bru` ne sont pas lus.

## 2. Importer

- Dans l’application, choisissez **Importer…** et donnez le fichier YAML exporté.
- En ligne de commande, donnez le fichier, ou le dossier qui contient `opencollection.yml` :

```bash
ufetch import ./ma-collection-bruno --directory ./shop
```

## Ce que vous retrouvez

| Dans Bruno                    | Dans u-fetch                                   |
| ----------------------------- | ---------------------------------------------- |
| Dossiers, requêtes            | Les mêmes, un fichier par requête              |
| Environnements                | Environnements ; les secrets vont au trousseau |
| Scripts `bru.*`, `req`, `res` | Les mêmes scripts, avec `dialect: bru`         |
| Dépôt Git                     | Un dépôt Git, avec une fusion par champ        |
| `bru run`                     | [`ufetch run`](../cli/run.md)                  |

## À vérifier

- Les **variables lues dans le système**, `{{process.env.NAME}}`, n’ont pas d’équivalent. Remplacez chacune par une variable secrète de l’environnement ; `UFETCH_VAR_NAME` donne alors sa valeur dans un terminal.
- Lisez le rapport, puis les scripts, puis choisissez **Approuver les scripts**.

Pour revenir en arrière, exportez la collection au format Bruno.
