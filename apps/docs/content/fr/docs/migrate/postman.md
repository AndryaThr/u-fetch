# Venir de Postman

## 1. Exporter depuis Postman

- **Tout** : dans les paramètres de votre compte Postman, exportez vos données. Vous obtenez un fichier ZIP ou JSON avec vos collections et vos environnements.
- **Une collection** : dans son menu, exportez-la au format v2.1. Exportez aussi ses environnements.

## 2. Importer

Choisissez **Importer…** et donnez le fichier. Un export de compte crée une collection pour chacune des vôtres. Importez les environnements dans la collection qui s’en sert.

## Ce que vous retrouvez

| Dans Postman                       | Dans u-fetch                                              |
| ---------------------------------- | --------------------------------------------------------- |
| Collection, dossiers, requêtes     | Les mêmes, un fichier par requête                         |
| Scripts pre-request et de test     | Les mêmes scripts, sans modification                      |
| Exemples                           | Exemples de la requête                                    |
| Environnements, variables globales | Les mêmes ; les secrets vont au trousseau                 |
| Valeur initiale et courante        | Pareil : seule la valeur initiale est partagée            |
| Collection Runner, Newman          | **Exécuter la collection**, [`ufetch run`](../cli/run.md) |
| Workspace, partage                 | Un dépôt Git                                              |
| Serveur de mock                    | [Serveur de mock](../mock.md), sur votre ordinateur       |
| Moniteur                           | [`ufetch schedule`](../cli/schedule.md) ou votre CI       |
| Visualizer                         | `pm.visualizer`                                           |

## À vérifier

1. Lisez le rapport de l’import.
2. Lisez les scripts, puis choisissez **Approuver les scripts**. D’ici là, ils ne s’exécutent pas.
3. Remplissez les secrets demandés : Postman ne les exporte pas toujours.

Non disponibles : `pm.vault`, les paquets téléchargés par un script (`npm:`, `jsr:`) et les fonctions liées au cloud de Postman.

## Essayer avant de changer

`ufetch run` lit une collection Postman sans la convertir, à la place de Newman :

```bash
ufetch run shop.postman_collection.json -e staging.postman_environment.json
```

Pour revenir en arrière, exportez la collection au format Postman v2.1.
