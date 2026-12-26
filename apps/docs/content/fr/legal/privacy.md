---
summary: L’application ne collecte rien et ne nous envoie rien. Vos collections, vos secrets et vos réponses restent sur votre machine. Ce site ne pose aucun cookie et ne suit personne.
---

# Confidentialité

Dernière modification : 2026-12-26.

## L’application de bureau et la commande

Elles n’ont ni compte ni télémétrie. Elles ne contactent que les serveurs que vous demandez : ceux de vos requêtes, vos dépôts git, votre fournisseur de modèle, vos proxys.

| Données                                | Où elles vivent                                    | Comment les supprimer                        |
| -------------------------------------- | -------------------------------------------------- | -------------------------------------------- |
| Collections                            | Le dossier que vous avez choisi, en fichiers texte | Supprimez le dossier                         |
| Historique, cookies, valeurs courantes | Le dossier `.ufetch/` de chaque collection         | Supprimez ce dossier                         |
| Secrets et jetons                      | Le trousseau de votre système                      | Depuis l’application, ou depuis le trousseau |
| Paramètres                             | Votre dossier utilisateur                          | Voir [Paramètres](../docs/settings.md)       |

Ce que vous envoyez à un hébergeur git ou à un fournisseur de modèle suit ses propres règles.

## L’application web

Elle fonctionne dans votre navigateur. Collections, historique et paramètres restent dans son stockage privé ; les secrets sont dans un coffre chiffré avec votre phrase de passe. Effacer les données du site dans le navigateur supprime tout.

Vos requêtes partent de votre navigateur et vont droit aux serveurs que vous appelez. Elles ne passent par un relais ou un agent que si vous en reliez un, et celui-ci est à vous ou à votre équipe.

## Ce site

- Il ne pose aucun cookie, ne montre aucune publicité et ne charge rien d’un autre domaine.
- Il retient votre thème et les étapes cochées d’un tutoriel dans le stockage de votre navigateur. Cela n’en sort jamais.
- Comme pour tout site, le serveur qui vous envoie une page reçoit votre adresse IP et l’adresse de la page.

## Vos droits et contact

Vous pouvez demander ce que nous détenons sur vous, le faire corriger ou supprimer, et saisir l’autorité de protection des données de votre pays. Écrivez à [{{contact}}](mailto:{{contact}}).
