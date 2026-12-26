---
summary: Les paramètres s’appliquent de l’ordinateur à la requête, et chaque valeur dit d’où elle vient. Thèmes et raccourcis se règlent au même endroit.
next: authentication.md, plugins.md, cli/settings.md
---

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

u-fetch ne contacte aucun serveur de lui-même. Le fetch automatique et la recherche de mises à jour sont désactivés par défaut. Il n’y a aucune télémétrie : un feedback ne part que si vous en écrivez un et cliquez sur « Envoyer ».

## Apparence

La page **Apparence** montre un aperçu qui suit vos choix :

- **Mode de couleurs** : clair, sombre, ou celui du système.
- **Schéma de couleurs** : plus de vingt schémas, chacun avec une version claire et une version sombre. Deux sont pensés pour le daltonisme et le fort contraste.
- **Couleur d’accent** : remplace celle du schéma.
- **Style de design** : plat, cartes, doux, contours ou anguleux.
- **Bordures entre les zones** et **étiquettes des méthodes**.

**Modifier les schémas** ouvre l’éditeur. Dupliquez un schéma intégré, changez ses couleurs, et vérifiez l’aperçu et les contrastes affichés à côté. Vous pouvez aussi importer un thème VS Code. Chaque version est un fichier, `<nom>-light.yaml` ou `<nom>-dark.yaml`, dans le dossier `themes` de vos paramètres.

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

Les raccourcis se changent dans **Paramètres > Raccourcis clavier**.
