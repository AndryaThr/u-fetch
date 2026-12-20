# 67 : Version web : git et synchronisation

> Exactement les mêmes écrans et fonctions git que sur le desktop, et la synchronisation de chaque collection avec un dépôt choisi par URL (HTTPS ou SSH ; GitHub, GitLab, Gitea/Forgejo, Bitbucket, Azure DevOps, auto-hébergé).

**Phase :** P7 · **Dépend de :** [20](20-git-base.md), [35](35-diff-merge-semantiques.md), [36](36-git-gestionnaire-avance.md), [66](66-web-agent.md)

## Mêmes fonctions
Statut et badges ; commit, branches, fetch, pull, push ; diff et merge sémantiques, résolution des conflits ; historique par élément, **git graph**, aperçu git de chaque collection ; branches, stash, tags, remotes, cherry-pick, revert, reset, annulation ; scan de secrets.

## Seul le moteur change
| Élément | Web |
|---|---|
| Moteur local | `isomorphic-git` sur OPFS. Diff, merge, scan et placement du graphe viennent du cœur WASM, partagé avec le desktop |
| Collections | Même gestionnaire avec favoris : chaque collection est un dossier OPFS et **son propre dépôt git** |
| Connecter un dépôt | L'utilisateur fournit **l'URL** : HTTPS (`https://github.com/org/api-tests.git`) ou SSH (`git@gitlab.com:org/api-tests.git`). L'app clone, ou pousse une collection locale vers ce dépôt |
| **HTTPS** | Jeton d'accès personnel dans le coffre chiffré ; OAuth (GitHub, GitLab) ensuite. Les forges n'envoient généralement pas de CORS pour le protocole git : le trafic passe par l'**agent** ou le relais. Un serveur configuré avec CORS est joignable en direct |
| **SSH** | **Via l'agent local**, qui utilise le `git` et l'agent SSH du système : **la clé privée n'entre jamais dans le navigateur**. L'UI l'explique si une URL SSH est saisie sans agent |
| Synchronisation | Manuelle par défaut ; automatique optionnelle (intervalle ou à chaque commit), activée explicitement |

## Critères d'acceptation
- [ ] Une collection clonée depuis GitHub et une autre depuis GitLab, en HTTPS puis en SSH (via l'agent) : modification, commit, push, puis pull dans le desktop, sans différence de fichiers.
- [ ] Le graphe git affiché est identique au desktop pour le même dépôt.
