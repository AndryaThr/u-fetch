# 68 : Version web : git et synchronisation

**Phase** P7 · **Statut** fait ; reste à vérifier avec de vrais dépôts GitHub et GitLab · **Dépend de** 21, 36, 37, 67

## But
Mêmes écrans et fonctions git que le desktop dans le navigateur ; chaque collection synchronisée avec un dépôt choisi par URL (HTTPS ou SSH ; GitHub, GitLab, Gitea/Forgejo, Bitbucket, Azure DevOps, auto-hébergé).

## À construire

| Élément | Web |
|---|---|
| Moteur local | `isomorphic-git` sur OPFS (adaptateur `fs` OPFS). Diff, merge, scan de secrets et placement du graphe : cœur WASM (logique portable de `uf-git`, isolée aux plans 21, 36, 38) |
| Collections | même gestionnaire (plan 11) ; chaque collection = dossier OPFS = son propre dépôt |
| Connecter un dépôt | URL HTTPS ou SSH ; clone, ou push d'une collection locale vers ce dépôt |
| HTTPS | jeton d'accès personnel dans le coffre (plan 66), OAuth GitHub/GitLab ensuite ; les forges n'envoient pas de CORS pour le protocole git → trafic par l'agent ou le relais (plan 67) ; un serveur configuré avec CORS est joignable en direct (`corsProxy` d'isomorphic-git = l'agent) |
| SSH | **via l'agent seulement** (git + agent SSH du système) ; la clé privée n'entre jamais dans le navigateur ; message explicatif si URL SSH sans agent |
| Synchronisation | manuelle par défaut ; automatique optionnelle (intervalle ou à chaque commit), activée explicitement |

Fonctions à couvrir : statut et badges ; commit, branches, fetch, pull, push ; diff et merge sémantiques, conflits ; historique par élément, git graph, aperçu git ; stash, tags, remotes, cherry-pick, revert, reset, annulation ; scan de secrets. Avec l'agent, déléguer les opérations au moteur natif plutôt qu'à isomorphic-git quand c'est plus fiable (rebase, signature).

## Tests
- Collection clonée depuis GitHub et depuis GitLab (dépôts de test), HTTPS puis SSH via l'agent : modifier, commiter, pousser ; pull dans le desktop ; aucune différence de fichiers.
- Graphe : mêmes lanes que le desktop pour le même dépôt (même code WASM, comparer les sorties).

## Critères d'acceptation
- [ ] Une collection clonée depuis GitHub et une autre depuis GitLab, en HTTPS puis en SSH (via l'agent) : modification, commit, push, puis pull dans le desktop, sans différence de fichiers. *(vérifié avec un serveur git HTTPS local avec compte, par le relais, puis dans un autre clone : `apps/web/e2e/relay.test.mjs`. GitHub, GitLab et SSH demandent les comptes du mainteneur)*
- [x] Le graphe git affiché est identique au desktop pour le même dépôt. *(`the_graph_is_the_one_git_draws`, avec les deux moteurs ; le dessin est le même code)*

## Réalisé
- `crates/uf-git/src/builtin/` : moteur libgit2 qui répond aux mêmes commandes que la CLI de git, avec les mêmes textes. Tout ce qui est au-dessus (statut, diff et merge sémantiques, historique, graphe, stash, tags, rebase, scan de secrets) est donc le code du bureau.
- `crates/uf-git/tests/engine.rs` : mêmes tests pour les deux moteurs.
- HTTPS avec un compte gardé dans le coffre, en direct ou par le relais ; message clair pour une adresse SSH sans agent. Avec l'agent, c'est git lui-même qui travaille.
- Synchronisation automatique au choix, désactivée par défaut, sur le bureau aussi : `git.autoFetch` (toutes les cinq minutes) et `git.syncAfterCommit` (pull puis push).

## Décisions et écarts
- libgit2 au lieu d'`isomorphic-git` : un seul moteur dans le cœur, avec merge, rebase et cherry-pick complets. Il est repris dans `vendor/git2` avec de petites corrections pour WASI.
- libgit2 ne range pas les commits comme `git log --topo-order` : le graphe se dessinait autrement. L'ordre de git est repris dans le moteur.
- Pas de signature des commits dans le navigateur : les clés n'y entrent pas. L'agent signe.
- La connexion OAuth à GitHub et GitLab n'est pas faite : elle demande une application déclarée chez chacun, au nom du projet. Le jeton d'accès suffit.
