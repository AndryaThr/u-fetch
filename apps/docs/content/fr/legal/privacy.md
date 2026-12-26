---
summary: L’application ne collecte rien d’elle-même. Nous recevons seulement le feedback que vous écrivez et envoyez. Ce site compte ses pages sans cookie et sans enregistrer votre adresse IP.
---

# Confidentialité

Dernière modification : 2026-12-26.

## L’application de bureau et la commande

Elles n’ont ni compte ni télémétrie, pas même le nombre de lancements. Elles ne contactent que les serveurs que vous demandez : ceux de vos requêtes, vos dépôts git, votre fournisseur de modèle, vos proxys. La seule chose qu’elles peuvent nous envoyer est un feedback, quand vous en écrivez un et cliquez sur « Envoyer ».

| Données                                | Où elles vivent                                    | Comment les supprimer                        |
| -------------------------------------- | -------------------------------------------------- | -------------------------------------------- |
| Collections                            | Le dossier que vous avez choisi, en fichiers texte | Supprimez le dossier                         |
| Historique, cookies, valeurs courantes | Le dossier `.ufetch/` de chaque collection         | Supprimez ce dossier                         |
| Secrets et jetons                      | Le trousseau de votre système                      | Depuis l’application, ou depuis le trousseau |
| Paramètres                             | Votre dossier utilisateur                          | Voir [Paramètres](../docs/settings.md)       |

Ce que vous envoyez à un hébergeur git ou à un fournisseur de modèle suit ses propres règles.

## L’application web

Elle fonctionne dans votre navigateur. Collections, historique et paramètres restent dans son stockage privé ; les secrets sont dans un coffre chiffré avec votre phrase de passe. Effacer les données du site dans le navigateur supprime tout.

Rien n’y est mesuré : ni requête, ni clic, ni erreur.

Vos requêtes partent de votre navigateur et vont droit aux serveurs que vous appelez. Elles ne passent par un relais ou un agent que si vous en reliez un, et celui-ci est à vous ou à votre équipe.

## Le feedback que vous envoyez

Vous pouvez nous écrire depuis l’application, la version web ou ce site. Rien ne part avant le clic sur « Envoyer ». Les informations techniques sont affichées avec leur valeur exacte, et rejoignent votre texte seulement si leur case est cochée. Aucune requête, adresse, réponse, variable ni aucun nom de collection n’est jamais ajouté.

Nous nous en servons pour corriger et améliorer u-fetch, et pour vous répondre si vous avez laissé un e-mail. Rien n’est vendu, partagé ni employé pour de la publicité. Voici tout ce qui est enregistré :

| Quoi                                                    | Nom dans la base                                                                                     |
| ------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| Numéro de suivi                                         | `feedback.ticket`, `feedback.id`                                                                     |
| Type choisi                                             | `feedback.kind`                                                                                      |
| Ce que vous avez écrit                                  | `feedback.title`, `feedback.message`, `feedback.steps`, `feedback.expected`, `feedback.actual`       |
| Votre e-mail, si vous l’avez donné                      | `feedback.email`                                                                                     |
| Version, système et langue, si vous avez coché la case  | `feedback.version`, `feedback.system`, `feedback.language`                                           |
| D’où il vient : bureau, web ou site                     | `feedback.source`                                                                                    |
| Date de réception, date de clôture                      | `feedback.created_at`, `feedback.closed_at`                                                          |
| Notre tri : statut, original d’un doublon, note interne | `feedback.status`, `feedback.duplicate_of`, `feedback.note`                                          |
| Empreinte du texte, pour refuser deux fois le même      | `feedback.content_hash`                                                                              |
| Dates des changements de statut                         | `feedback_history.id`, `feedback_history.feedback`, `feedback_history.at`, `feedback_history.status` |

## Ce site

- Il ne pose aucun cookie, ne montre aucune publicité et ne charge rien d’un autre domaine.
- Il retient votre thème et les étapes cochées d’un tutoriel dans le stockage de votre navigateur. Cela n’en sort jamais.
- Il compte les pages vues et les téléchargements, pour savoir ce qui est lu et quels systèmes comptent. Une visite n’est jamais enregistrée seule : elle ajoute seulement un aux totaux du jour.
- Votre adresse IP sert en mémoire à limiter les abus et à estimer le nombre de visiteurs du jour, mêlée à une valeur tirée au hasard, changée chaque jour et jamais conservée. Elle n’est jamais écrite, ni dans notre base, ni dans nos journaux.
- Ce site et son application web passent par Cloudflare, qui achemine les échanges et les protège des abus. Cloudflare voit donc votre adresse IP et ce qui transite, feedback compris, selon [sa politique de confidentialité](https://www.cloudflare.com/privacypolicy/).
- Si votre navigateur envoie « Do Not Track » ou « Global Privacy Control », rien n’est compté.

| Ce qui est compté                                                  | Nom dans la base                                                                                            |
| ------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------- |
| Pages lues, par page, et clics sur « Ouvrir l’application web »    | `views`, `page`, `open-app`                                                                                 |
| Visiteurs estimés, par jour                                        | `visitors`                                                                                                  |
| Domaine du site d’où vous venez, jamais son adresse complète       | `referrer`                                                                                                  |
| Langue, famille de navigateur et famille de système                | `language`, `browser`, `system`                                                                             |
| Téléchargements par jour, par version, système et type de paquet   | `downloads`, `download-version`, `download-system`, `download-kind`                                         |
| Chaque téléchargement : sa date et son fichier, sans rien sur vous | `downloads.id`, `downloads.at`, `downloads.version`, `downloads.file`, `downloads.system`, `downloads.kind` |

## Où, et combien de temps

Tout est enregistré sur le serveur de ce site, administré par une seule personne. Des copies sont faites chaque jour ; elles sont chiffrées et supprimées après 30 jours.

- E-mail : effacé 90 jours après la clôture du feedback.
- Feedback : supprimé après 24 mois.
- Date de chaque téléchargement : effacée après 13 mois. Seuls restent les totaux par jour, qui ne disent rien d’une personne.

## Supprimer un feedback

Écrivez à [{{contact}}](mailto:{{contact}}) avec son numéro de suivi, affiché après l’envoi. Ni compte ni pièce d’identité ne sont demandés. Il quitte les copies 30 jours plus tard au plus.

## Vos droits et contact

Vous pouvez demander ce que nous détenons sur vous, le faire corriger ou supprimer, et saisir l’autorité de protection des données de votre pays. Écrivez à [{{contact}}](mailto:{{contact}}).
