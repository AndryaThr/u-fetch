# 85 : Connexion aux dépôts git

**Phase** P9 · **Statut** fait · **Dépend de** 21, 37 · Issu du plan 78

## But
Prévu au plan 21 et jamais fait : `git` est lancé sans terminal, donc une clé SSH à passphrase non chargée dans l'agent échoue, ou attend une réponse que personne ne voit.

## À faire
- [x] Quand git ou SSH pose une question (passphrase, nom d'utilisateur, mot de passe), une fenêtre de l'application la montre, avec le dépôt et la clé concernés, et transmet la réponse (`GIT_ASKPASS`, `SSH_ASKPASS` avec `SSH_ASKPASS_REQUIRE=force`).
- [x] Un gestionnaire d'identifiants déjà configuré garde la priorité ; l'agent SSH et les clés déjà chargées servent sans question.
- [x] Case « Charger la clé dans l'agent SSH », proposée seulement si un agent tourne.
- [x] Première connexion à un serveur SSH : l'empreinte est affichée et doit être acceptée. Une empreinte qui a changé est refusée, avec une explication.
- [x] Le fetch automatique ne pose jamais de question : il échoue vite, et la barre git montre « connexion requise » ; un clic lance la demande.
- [x] « Annuler » arrête l'opération et le processus git ; aucune ne reste bloquée. Un refus donne un message clair et permet de réessayer.
- [x] La réponse n'est ni enregistrée, ni écrite dans les journaux, la console ou les arguments d'un processus. L'échange entre git et l'application passe par un canal local protégé par un jeton à usage unique.
- [x] Tests avec un serveur SSH local et des clés jetables : bonne et mauvaise passphrase, annulation, serveur inconnu, empreinte changée, fetch automatique. Aucune clé ni aucun agent de l'utilisateur n'est touché.
- [x] Aide mise à jour dans les trois langues.

## Décisions
- **Le programme qui pose la question est u-fetch lui-même** : git et ssh lancent `ufetch` (ou l'application) avec la question en argument. Reconnu à une variable d'environnement et à la forme de l'argument, il la porte par une connexion à `127.0.0.1`, avec un jeton aléatoire qui ne vaut que pour une commande git et disparaît avec elle. Un crochet git qui lance `ufetch` garde sa commande.
- **Un jeton par commande git, pas par question** : git et ssh ne peuvent pas recevoir un nouveau jeton entre deux questions de la même commande.
- **Silence par défaut** : hors d'une action de l'utilisateur, toute question est refusée aussitôt et le gestionnaire d'identifiants de Git pour Windows n'ouvre pas de fenêtre. L'erreur `git-sign-in-needed` fait afficher « Connexion requise ».
- **Cinq minutes pour répondre**, puis l'opération est annulée. Annuler arrête git et le ssh qu'il a lancé.
- **Agent SSH** : la clé est chargée par le `ssh-add` placé à côté du `ssh` que git utilise. Sous Windows, celui de Git et celui du système ont chacun leur agent.
- **Signature des commits** : la passphrase d'une clé de signature SSH passe par la même fenêtre.
- **Version web** : le moteur git du navigateur a déjà sa propre demande de compte (plan 68).
