# 85 : Connexion aux dépôts git

**Phase** P9 · **Statut** à faire · **Dépend de** 21, 37 · Issu du plan 78

## But
Prévu au plan 21 et jamais fait : `git` est lancé sans terminal, donc une clé SSH à passphrase non chargée dans l'agent échoue, ou attend une réponse que personne ne voit.

## À faire
- [ ] Quand git ou SSH pose une question (passphrase, nom d'utilisateur, mot de passe), une fenêtre de l'application la montre, avec le dépôt et la clé concernés, et transmet la réponse (`GIT_ASKPASS`, `SSH_ASKPASS` avec `SSH_ASKPASS_REQUIRE=force`).
- [ ] Un gestionnaire d'identifiants déjà configuré garde la priorité ; l'agent SSH et les clés déjà chargées servent sans question.
- [ ] Case « Charger la clé dans l'agent SSH », proposée seulement si un agent tourne.
- [ ] Première connexion à un serveur SSH : l'empreinte est affichée et doit être acceptée. Une empreinte qui a changé est refusée, avec une explication.
- [ ] Le fetch automatique ne pose jamais de question : il échoue vite, et la barre git montre « connexion requise » ; un clic lance la demande.
- [ ] « Annuler » arrête l'opération et le processus git ; aucune ne reste bloquée. Un refus donne un message clair et permet de réessayer.
- [ ] La réponse n'est ni enregistrée, ni écrite dans les journaux, la console ou les arguments d'un processus. L'échange entre git et l'application passe par un canal local protégé par un jeton à usage unique.
- [ ] Tests avec un serveur SSH local et des clés jetables : bonne et mauvaise passphrase, annulation, serveur inconnu, empreinte changée, fetch automatique. Aucune clé ni aucun agent de l'utilisateur n'est touché.
- [ ] Aide mise à jour dans les trois langues.
