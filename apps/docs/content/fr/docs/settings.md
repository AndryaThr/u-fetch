# Paramètres et raccourcis

`Ctrl+,` ouvre les paramètres. Sous chaque valeur, u-fetch montre d’où elle vient et propose de revenir à la valeur héritée.

## Niveaux

Du plus faible au plus fort :

1. Les valeurs par défaut de l’application.
2. L’ordinateur : `config\settings.default.yaml` dans le dossier d’installation sous Windows, `/etc/u-fetch/settings.yaml` sous Linux. Un administrateur peut y mettre un proxy ou une autorité.
3. Vous : `%APPDATA%\u-fetch\settings.yaml` sous Windows, `~/.config/u-fetch/settings.yaml` sous Linux.
4. La collection, puis le dossier, puis la requête, pour ce qui touche aux requêtes.
5. Les options de la ligne de commande.

Le fichier peut être modifié à la main : un changement s’applique aussitôt, et une valeur invalide est ignorée avec un avertissement. [`ufetch settings`](cli/settings.md) fait la même chose dans un terminal.

## Accès au réseau

u-fetch ne contacte aucun serveur de lui-même. Le fetch automatique et la recherche de mises à jour sont désactivés par défaut. Il n’y a aucune télémétrie.

## Raccourcis

| Raccourci                    | Action                               |
| ---------------------------- | ------------------------------------ |
| `Ctrl+K`                     | Palette de commandes                 |
| `Ctrl+Entrée`                | Envoyer la requête                   |
| `Ctrl+S`                     | Enregistrer                          |
| `Ctrl+T`, `Ctrl+W`           | Nouvel onglet, fermer l’onglet       |
| `Ctrl+Maj+T`                 | Rouvrir l’onglet fermé               |
| `Ctrl+Tab`, `Ctrl+Maj+Tab`   | Onglet suivant, onglet précédent     |
| `Ctrl+Maj+F`                 | Chercher dans toutes les collections |
| `Ctrl+1` à `Ctrl+9`          | Collection favorite                  |
| `Ctrl+B`                     | Montrer ou cacher la barre latérale  |
| `Ctrl+Alt+L`                 | Réponse en dessous ou à côté         |
| `Ctrl+=`, `Ctrl+-`, `Ctrl+0` | Agrandir, réduire, taille normale    |
| `Ctrl+Maj+N`                 | Nouvelle fenêtre                     |
| `Ctrl+,`                     | Paramètres                           |

Les raccourcis se changent dans **Paramètres > Raccourcis**.
