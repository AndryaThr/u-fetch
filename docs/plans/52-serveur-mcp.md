# 52 : Serveur MCP

**Phase** P3 (outils de spec avec le plan 53) · **Statut** à faire · **Dépend de** 31, 34, 41, 45, 46

## But
Exposer le workspace aux agents IA par MCP : lister/lire les requêtes, les envoyer avec environnements et auth configurés, lancer des automatisations, et (si autorisé) écrire des requêtes. **L'agent ne voit jamais les secrets.** Transport local uniquement.

## Lancement

| Mode | Commande / réglage | Détail |
|---|---|---|
| stdio (défaut) | `ufetch mcp --workspace ./mon-api` | lancé par le client (Claude Code, Claude Desktop, IDE) |
| HTTP streamable | `ufetch mcp --http --port 7341` | `127.0.0.1` uniquement, jeton aléatoire au démarrage (`Authorization: Bearer`), vérification d'`Origin` (DNS rebinding) |
| Intégré à l'app | Paramètres → « Serveur MCP » | expose la collection ouverte ; envois marqués « agent » dans l'historique ; confirmations dans l'UI |

```bash
claude mcp add ufetch -- ufetch mcp --workspace /chemin/vers/mon-api
```

## Outils
Schémas d'entrée/sortie générés depuis les types Rust des commandes (`schemars`).

### Lecture (`read-only` et au-delà)
| Outil | Entrée | Sortie |
|---|---|---|
| `list_collections` | `favoritesOnly?`, `tag?` | collections autorisées (`mcp.collections`, défaut : celle de `--workspace`) |
| `workspace_info` | `collection?` | nom, environnements, comptes, branche, état git |
| `list_requests` | `folder?`, `query?`, `protocol?`, `cursor?` | id, nom, méthode, URL non résolue, chemin (paginé) |
| `get_request` | `id`/`path`, `environment?`, `resolved?` | définition ; résolue avec secrets masqués (`«secret:apiKey»`) |
| `list_environments`, `get_environment` | `name` | variables ; secrets : nom + « défini » seulement |
| `search` | `text`, `scope?` | correspondances |
| `list_automations`, `get_automation` | `id` | définition |
| `get_history`, `get_history_entry` | filtres / `id`, `select?` | envois passés, body tronqué |
| `get_run` | `runId` | état et rapport |
| `git_status`, `git_log` | `path?`, `branch?`, `limit?` | lecture seule ; jamais de commit ni de push |
| `generate_code` | `id`, `language` | secrets remplacés par des variables d'environnement |
| `diff_responses` | deux `historyId` | diff sémantique (plan 39) |

### Exécution (`execute`, défaut)
| Outil | Entrée | Sortie |
|---|---|---|
| `send_request` | `id`/`path`, `environment?`, `variables?`, `override?`, `select?` | statut, headers, timings, body tronqué/résumé, tests, `historyId` |
| `send_adhoc_request` | requête complète (schéma `.req.yaml`), `environment?` | idem ; hôtes autorisés seulement |
| `run_automation` | `id`, `inputs?`, `environment?`, `delayMs?`, `timeoutMs?`, `dryRun?` | `runId` immédiat ; progression par notifications MCP ; résumé, fichiers écrits, échecs. `dryRun` : liste des requêtes qui seraient envoyées |
| `run_collection` | `folder?`, `environment?`, `iterations?`, `dataFile?` | `runId`, puis rapport |
| `cancel_run` | `runId` | — |

### Écriture (`write`, désactivé par défaut ; ne commite jamais)
`create_request`, `update_request`, `delete_request`, `create_automation`, `update_automation` (même validation que l'UI) ; `set_variable` (non secrète) ; `import` (avec rapport) ; `export`.

### Protocoles (P3)
`graphql_schema` (résumé et recherche, pas tout le SDL), `send_graphql` (validée avant envoi) ; `list_soap_operations`, `describe_soap_operation`, `send_soap` (paramètres JSON → enveloppe construite et validée) ; `realtime_connect`, `realtime_send`, `realtime_wait`, `realtime_messages`, `realtime_close`, `realtime_list` (≤ 5 connexions, ≤ 5 min par défaut, hôtes autorisés, fermeture en fin de session MCP).

### Spec (avec 53)
`validate_against_spec`, `sync_from_spec` (aperçu puis application en `write`), `infer_schema`.

## Ressources et prompts
- Ressources (avec abonnement) : `ufetch://workspace`, `ufetch://requests/{id}`, `ufetch://automations/{id}`, `ufetch://environments/{name}` (masqué), `ufetch://history/{id}`, `ufetch://history/{id}/body` (par plages), `ufetch://runs/{id}/report`, `ufetch://specs/{name}` (P4).
- Prompts : `tester_endpoint`, `diagnostiquer_echec`, `creer_automatisation` (validé en `dryRun`), `expliquer_reponse`.

## Sécurité
```yaml
# ufetch.yaml (partagé), surchargeable par le CLI ou les paramètres de l'app
mcp:
  mode: execute                    # read-only | execute | write
  environments: [dev, staging]     # défaut : tous sauf `protected`
  readOnlyEnvironments: [staging]  # GET, HEAD, OPTIONS seulement
  allowedHosts: []                 # en plus des hôtes des environnements, pour send_adhoc_request
  confirm: [write, delete, protected]
```
| Risque | Mesure |
|---|---|
| Fuite de secrets | filtre de sortie unique (`mask` du plan 15, dans `uf-core`) appliqué à chaque sortie d'outil, notification et ressource : secrets du trousseau, `.age`, extraits `secret`, jetons OAuth → `«secret»` |
| Action en production | environnements `protected` exclus ; `readOnlyEnvironments` ; `execute` n'écrit aucun fichier |
| SSRF / exfiltration | `send_adhoc_request` limité aux hôtes des environnements autorisés, `localhost`, `allowedHosts` |
| Action non voulue | confirmation pour `confirm` : UI si l'app est ouverte, sinon elicitation MCP, sinon refus |
| Injection de prompt | bodies balisés « données non fiables » dans la description des outils ; aucun outil n'exécute un contenu de réponse |
| Traçabilité | chaque appel dans l'historique avec l'origine `mcp:<client>`, l'outil et les paramètres masqués |
| Réseau | stdio par défaut ; HTTP : `127.0.0.1`, jeton, `Origin` vérifié |

## Économie de contexte
- Body > 16 Ko (réglable) : début, taille, structure (clés/types, schéma inféré) + lien `ufetch://history/{id}/body`.
- `select` (JSONPath ou jq) côté serveur.
- Listes paginées (`cursor`), résumés.
- Exécutions longues : `runId` immédiat + notifications.

## À construire
- `crates/uf-mcp` : SDK officiel `rmcp` (serveur), version de spec MCP en vigueur au début de P3 ; uniquement au-dessus de la façade `uf-core` (aucune logique métier propre).
- Sous-commande `ufetch mcp` (plan 34) ; dans l'app, le même crate dans le process Tauri.
- Paramètres « Serveur MCP » (plan 09) : activation, mode, port.
- Section `mcp` du `Manifest` (corpus, schéma).

## Tests
- Intégration avec le client `rmcp` : chaque outil, chaque mode de permission, stdio et HTTP, contre le backend de test.
- Secrets : injecter des secrets connus (variables, jetons OAuth, extraits `secret`), scanner toutes les sorties d'outils, notifications, ressources.
- Refus effectifs : environnement protégé, méthode interdite, hôte hors liste, écriture en `execute`.
- Réponse de 50 Mo : sortie < 16 Ko ; ressource `body` relue en entier.
- HTTP : sans jeton ou `Origin` étranger → refusé.

## Critères d'acceptation
- [ ] Tests d'intégration avec un client MCP (`rmcp` client) contre le [backend de test](04-backend-de-test.md) : chaque outil, chaque mode de permission, stdio et HTTP.
- [ ] **Aucun secret dans aucune sortie** : test automatisé qui injecte des secrets connus (variables, jetons OAuth, extraits marqués `secret`) puis scanne toutes les réponses d'outils, notifications et ressources.
- [ ] Les accès refusés le sont vraiment : environnement protégé, méthode interdite en lecture seule, hôte hors liste, écriture en mode `execute`.
- [ ] Une réponse de 50 Mo renvoyée par `send_request` reste sous 16 Ko dans la sortie de l'outil, et la ressource `body` permet de la relire entièrement.
- [ ] Le serveur est validé par l'outil d'inspection officiel MCP (MCP Inspector) et fonctionne avec Claude Code et Claude Desktop.
- [ ] En mode HTTP, une requête sans jeton ou avec un `Origin` étranger est refusée.
