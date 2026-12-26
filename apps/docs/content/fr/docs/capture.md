---
summary: Enregistrez les échanges d’un navigateur, d’une application ou d’un émulateur, puis faites de ceux que vous choisissez des requêtes.
badge: desktop
next: import-export.md, requests.md, settings.md
---

# Capturer le trafic

Le proxy de capture enregistre les échanges HTTP d’un navigateur, d’une application ou d’un émulateur. Vous choisissez ensuite ceux qui deviennent des requêtes de la collection.

## Capturer

1. Ouvrez une collection, puis l’outil **Proxy de capture**, et cliquez sur **Démarrer**.
2. Réglez l’adresse affichée (`http://127.0.0.1:8899` par défaut) comme proxy HTTP et HTTPS du programme à observer.
3. Utilisez ce programme : les échanges apparaissent au fur et à mesure. Les filtres portent sur l’URL, la méthode, le statut et le contenu.
4. Cochez les échanges utiles, puis cliquez sur **Importer la sélection…**.

Le protocole est reconnu : HTTP, GraphQL, SOAP, WebSocket et flux d’événements (SSE). Les messages reçus sont enregistrés avec la requête.

Le proxy n’écoute que sur cet ordinateur. Fermer la fenêtre ne l’arrête pas ; quitter u-fetch l’arrête et efface la capture.

## Lire le trafic HTTPS

Le programme observé doit faire confiance à l’autorité de certification créée sur votre ordinateur. Rien n’est installé sans votre accord :

- **Installer dans le système** l’ajoute au magasin de certificats, après confirmation. **Retirer du système** l’enlève : faites-le quand vous avez fini.
- **Enregistrer le certificat…** donne un fichier `.crt` à ajouter dans un seul programme : un profil de navigateur, un émulateur.

La clé de cette autorité est propre à votre ordinateur et reste dans son trousseau.

## Identifiants

À l’import, les en-têtes d’identification (`Authorization`, `Cookie`, clés d’API) deviennent des variables secrètes d’un nouvel environnement : leurs valeurs vont dans le trousseau, pas dans les fichiers. Les mots de passe envoyés dans un body, eux, restent dans la requête : relisez l’aperçu.

Un export **HAR** contient les échanges tels quels, cookies et jetons compris.

## Paramètres

Dans **Paramètres › Proxy de capture** : le port, les hôtes ignorés (ni déchiffrés ni enregistrés, par exemple `["*.banque.fr"]`) et la taille au-delà de laquelle un body enregistré est coupé.

## Limites

- Les applications qui n’acceptent que leur propre certificat (_certificate pinning_) refusent la connexion : ajoutez leur hôte aux hôtes ignorés.
- Le proxy joint les serveurs directement, sans passer par le proxy réglé pour vos requêtes.
- Le body binaire d’une requête n’est pas repris dans le HAR ni dans l’import.
- HTTP/3 n’est pas capturé : les navigateurs reviennent d’eux-mêmes à HTTP/2 derrière un proxy.
