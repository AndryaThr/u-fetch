---
summary: Partagez une collection comme du code : changements, branches, fusions et historique, avec le Git et les clés de votre ordinateur. Rien ne part sans votre action.
badge: desktop
next: cli/scan.md, format.md, ci/github-actions.md
---

# Git

Une collection est un dossier dans un dépôt Git : le sien, ou celui de votre projet. u-fetch utilise le Git installé sur votre ordinateur, avec vos clés et votre configuration. Rien ne part sans une action de votre part.

## Au quotidien

La barre du bas montre le dépôt de la collection, la branche, les fichiers indexés ou modifiés, et les commits à tirer ou à pousser. Un clic ouvre l’outil **Git** ; les boutons de droite lancent un fetch, un pull ou un push.

Ouvrez l’outil **Git** :

1. **Changements** liste les fichiers modifiés. Cochez des fichiers, ou seulement des lignes.
2. Écrivez un message et committez. Le scan de secrets lit d’abord les fichiers, et arrête le commit s’il trouve un jeton ou un mot de passe.
3. **Pull**, puis **Push**.

Branches, dépôts distants, étiquettes, remisages, rebase interactif et graphe de l’historique sont dans la même fenêtre. Avant une opération dangereuse, un aperçu dit ce qui sera perdu ; **Annuler** revient une opération en arrière.

## Se connecter à un dépôt

Vos clés, votre agent SSH et votre gestionnaire d’identifiants servent d’abord, comme dans un terminal. S’il manque une réponse, u-fetch montre la question de Git, avec le dépôt et la clé concernés :

- la passphrase d’une clé SSH, un nom d’utilisateur, un mot de passe ou un jeton d’accès. u-fetch transmet la réponse à Git et ne la garde pas. Si un agent SSH tourne, une case permet d’y charger la clé ;
- l’empreinte d’un serveur SSH à la première connexion. Comparez-la avec celle que publie votre hébergeur avant de l’accepter.

**Annuler** arrête l’opération. Si la clé d’un serveur connu a changé, u-fetch refuse la connexion et dit pourquoi.

Le fetch automatique ne pose jamais de question : la barre du bas affiche **Connexion requise**, et un clic lance la demande.

## Conflits

Les fichiers sont fusionnés champ par champ, pas ligne par ligne. Si un collègue change l’adresse et vous un en-tête, il n’y a pas de conflit. Quand le même champ a changé des deux côtés, vous choisissez la version, champ par champ.

Pour avoir la même fusion avec `git merge` dans un terminal, choisissez d’installer le driver de fusion.

## Historique d’une requête

Le menu d’une requête montre ses versions, qui a changé chaque champ, et restaure une ancienne version.

## Ce qui n’est jamais committé

Le dossier `.ufetch/` contient l’historique, les cookies et les valeurs courantes des variables. Le fichier `.gitignore` écrit par u-fetch l’exclut. Les secrets sont dans le trousseau du système.
