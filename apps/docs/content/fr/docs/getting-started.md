# Démarrer

## Première collection

1. Choisissez **Nouvelle collection**, un nom et un dossier.
2. u-fetch crée le dossier avec son fichier `ufetch.yaml` et en fait un dépôt Git.
3. Ajoutez une requête depuis le menu de l’arbre.

Chaque requête est un petit fichier YAML. Vous pouvez le lire, le relire en revue et le partager avec Git, comme le reste de votre code.

## Première requête

1. Saisissez une adresse, par exemple `https://api.example.com/users`.
2. Appuyez sur `Ctrl+Entrée`.
3. Lisez le statut, les temps, les en-têtes et le corps dans le panneau de réponse.

`Ctrl+K` ouvre la palette de commandes : elle retrouve chaque outil, requête et paramètre.

## Ne pas se répéter

Mettez l’adresse du serveur dans un environnement, sous le nom `baseUrl`, puis écrivez `{{baseUrl}}/users`. Changer d’environnement change le serveur de toutes les requêtes. Voir [Variables et secrets](variables.md).

## Reprendre vos collections

**Importer…**, sur l’écran d’accueil, lit les fichiers de Postman, Insomnia, Bruno, SoapUI et de beaucoup d’autres. Un rapport liste ce qui n’a pas pu être converti exactement. Voir [Import et export](import-export.md).

## Ensuite

- [Requêtes et réponses](requests.md)
- [Authentification](authentication.md)
- [Scripts et tests](scripts.md)
- [Automatisations](automations.md)
