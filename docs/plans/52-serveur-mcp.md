# 52 : Serveur MCP

> u-fetch expose son workspace aux agents IA (Claude Code, Claude Desktop, IDE, tout client MCP) via le **Model Context Protocol**. Un agent peut ainsi :
> - lister et lire les requêtes de la collection ;
> - les envoyer avec les environnements et l'auth déjà configurés ;
> - lancer des [automatisations](31-automatisations-etapes.md) et lire leurs résultats ;
> - et, si on l'autorise, créer ou modifier des requêtes.
>
> **L'agent ne voit jamais les secrets.**

**Phase :** P3 (outils liés aux specs : avec le plan [53](53-openapi-spec.md)) · **Dépend de :** [31](31-automatisations-etapes.md), [34](34-cli-profils.md), [41](41-moteur-temps-reel.md), [45](45-graphql-avance.md), [46](46-soap-complet.md)

## 1. Pourquoi

- **Développement assisté :** pendant qu'il code une API, un agent peut la tester tout de suite avec les vraies requêtes de l'équipe (bons headers, bonne auth, bon environnement), au lieu de bricoler des commandes `curl`.
- **Diagnostic :** « pourquoi cette requête renvoie 403 en staging ? ». L'agent lit la requête, l'historique et la réponse, compare avec dev et propose une correction.
- **Création :** à partir d'une spec, d'un ticket ou d'un échange, l'agent écrit les requêtes, les tests et les automatisations. Tout passe par des fichiers YAML relus dans git comme n'importe quelle modification.
- **Hors ligne :** le transport est local (stdio ou `127.0.0.1`). Avec un LLM local, rien ne quitte la machine.

## 2. Lancement et transports

| Mode | Commande / réglage | Usage |
|---|---|---|
| **stdio** (défaut) | `ufetch mcp --workspace ./mon-api` | Le client MCP lance le process. C'est le cas le plus courant (Claude Code, Claude Desktop, IDE) |
| **HTTP streamable** | `ufetch mcp --http --port 7341` | Plusieurs clients ou client distant sur la même machine. Écoute **uniquement sur 127.0.0.1**, jeton d'accès aléatoire généré au démarrage (`Authorization: Bearer`), vérification de l'en-tête `Origin` (protection contre le DNS rebinding) |
| **Intégré à l'app** | Réglages → « Serveur MCP » | Expose le workspace **ouvert** dans l'app. Les actions de l'agent apparaissent en direct : requêtes envoyées dans l'historique marquées « agent », automatisations dans la chronologie. Les confirmations s'affichent dans l'UI |

Exemple de déclaration côté client :
```bash
claude mcp add ufetch -- ufetch mcp --workspace /chemin/vers/mon-api
```
```json
{ "mcpServers": { "ufetch": { "command": "ufetch", "args": ["mcp", "--workspace", "/chemin/vers/mon-api"] } } }
```

## 3. Outils (tools)

Les schémas d'entrée et de sortie des outils sont **générés depuis les mêmes types Rust** que les commandes de l'app et du CLI (`schemars`) : une seule source de vérité, aucune dérive.

### Lecture (mode `read-only` et au-delà)

| Outil | Entrée | Sortie |
|---|---|---|
| `list_collections` | `favoritesOnly?`, `tag?` | Collections connues du gestionnaire (nom, chemin, étiquettes, favori), limitées à celles que la configuration MCP autorise (`mcp.collections`, par défaut la collection passée à `--workspace`) |
| `workspace_info` | `collection?` | Nom, environnements, nombre de requêtes et d'automatisations, branche git, état (modifié ou propre) |
| `list_requests` | `folder?`, `query?`, `protocol?`, `cursor?` | Arbre ou liste paginée : id, nom, méthode, URL (non résolue), chemin |
| `get_request` | `id` ou `path`, `environment?`, `resolved?` | Définition complète. Avec `resolved: true`, les variables sont substituées et **les secrets masqués** (`«secret:apiKey»`) |
| `list_environments` / `get_environment` | `name` | Variables avec leur valeur. Les secrets n'exposent que leur nom et le fait qu'ils sont définis |
| `search` | `text`, `scope?` (requêtes, scripts, historique) | Correspondances avec emplacement |
| `list_automations` / `get_automation` | `id` | Définition de l'automatisation |
| `get_history` / `get_history_entry` | filtres / `id` | Envois passés : requête émise, statut, timings ; body tronqué (voir §5) |
| `get_run` | `runId` | État et rapport d'une exécution (runner ou automatisation) |
| `git_status`, `git_log` | `path?`, `branch?`, `limit?` | État du dépôt (branche, avance/retard, modifications) ; historique avec diff sémantique résumé. Lecture seule : l'agent ne commite ni ne pousse jamais |
| `generate_code` | `id`, `language` | Snippet (curl, fetch, Python…), secrets remplacés par des variables d'environnement |
| `diff_responses` | deux `historyId` | Diff sémantique |

### Exécution (mode `execute`, le défaut)

| Outil | Entrée | Sortie |
|---|---|---|
| `send_request` | `id` ou `path`, `environment?`, `variables?` (surcharges), `override?` (toute partie de la requête, comme une étape d'automatisation) | Statut, headers, timings, body (tronqué ou résumé selon la taille), résultats des tests, `historyId` |
| `send_adhoc_request` | Requête complète intégrée (**même schéma qu'un `.req.yaml`**), `environment?` | Idem. Soumis à la liste d'hôtes autorisés (§4) |
| `run_automation` | `id`, `inputs?`, `environment?`, `delayMs?`, `timeoutMs?`, `dryRun?` | `runId` immédiatement. Progression par **notifications MCP** (étape, page, éléments collectés). À la fin : résumé, sorties (chemins des fichiers écrits), échecs |
| `run_collection` | `folder?`, `environment?`, `iterations?`, `dataFile?` | `runId`, puis rapport (tests réussis et échoués) |
| `cancel_run` | `runId` | — |

`dryRun: true` résout et valide l'automatisation et renvoie la liste des requêtes qui **seraient** envoyées, sans rien envoyer. C'est utile pour qu'un agent vérifie son travail.

### Écriture (mode `write`, désactivé par défaut)

| Outil | Effet |
|---|---|
| `create_request` / `update_request` / `delete_request` | Crée ou modifie un fichier `.req.yaml` (même validation que l'UI) |
| `create_automation` / `update_automation` | Idem pour `.auto.yaml` |
| `set_variable` | Variable non secrète d'un environnement (les secrets restent du ressort de l'humain) |
| `import` | Importe un fichier (Postman, OpenAPI, HAR…) dans le workspace, avec le rapport d'import |
| `export` | Exporte vers un format donné, dans un fichier |

Les écritures **ne commitent jamais**. Elles laissent des modifications dans l'arbre de travail, que l'humain relit (diff sémantique) et commite.

### Protocoles spécialisés (P3)

| Outils | Rôle |
|---|---|
| `graphql_schema`, `send_graphql` | Résumé et recherche dans le schéma (sans renvoyer tout le SDL) ; envoi d'une requête validée avant l'envoi (plan [45](45-graphql-avance.md)) |
| `list_soap_operations`, `describe_soap_operation`, `send_soap` | L'agent fournit les paramètres **en JSON** ; u-fetch construit, valide et envoie l'enveloppe (plan [46](46-soap-complet.md)) |
| `realtime_connect`, `realtime_send`, `realtime_wait`, `realtime_messages`, `realtime_close`, `realtime_list` | Sessions WebSocket, SSE et Socket.IO, avec des garde-fous (connexions simultanées, durée max, fermeture en fin de session MCP) (plan [41](41-moteur-temps-reel.md)). Au plus 5 connexions simultanées et 5 minutes par défaut ; liste d'hôtes autorisés ; secrets masqués dans les messages |

### Spec (avec le plan 53)
`validate_against_spec`, `sync_from_spec` (aperçu du diff, puis application en mode `write`), `infer_schema`.

## 4. Sécurité et permissions

Configuration dans `ufetch.yaml` (partagée) et surchargeable par l'option du CLI ou le réglage de l'app (local) :

```yaml
mcp:
  mode: execute                  # read-only | execute | write
  environments: [dev, staging]   # environnements utilisables par l'agent (défaut : tous sauf ceux marqués « protected »)
  readOnlyEnvironments: [staging]  # seulement GET, HEAD et OPTIONS sur ceux-ci
  allowedHosts: []               # hôtes en plus de ceux des environnements, pour send_adhoc_request
  confirm: [write, delete, protected]  # actions qui demandent une confirmation humaine
```

| Risque | Mesure |
|---|---|
| Fuite de secrets vers le LLM | Les secrets sont résolus **dans u-fetch**, jamais renvoyés. Toute valeur secrète connue (trousseau, `.age`, extraits marqués `secret`, jetons OAuth) est **remplacée par `«secret»`** dans toutes les sorties : bodies, headers, logs, rapports. C'est un filtre de sortie unique, appliqué à chaque outil |
| Action destructrice en production | Les environnements `protected` (prod par défaut) sont exclus de l'accès agent ; `readOnlyEnvironments` limite les méthodes. Le mode par défaut, `execute`, n'écrit aucun fichier |
| Requêtes vers des hôtes arbitraires (exfiltration, SSRF) | `send_adhoc_request` est limité aux hôtes des environnements autorisés, à `localhost` et à `allowedHosts` |
| Action non voulue | Confirmation humaine pour les catégories listées dans `confirm` : dans l'UI si l'app est ouverte, sinon via l'**elicitation MCP** si le client la supporte, sinon refus |
| Injection de prompt via une réponse d'API | Les bodies renvoyés sont balisés comme **données non fiables** dans la description des outils. Aucun outil n'exécute de contenu issu d'une réponse |
| Traçabilité | Chaque appel MCP est enregistré dans l'historique local avec l'origine `mcp:<nom du client>`, l'outil et les paramètres (secrets masqués) |
| Exposition réseau | stdio par défaut. En HTTP : `127.0.0.1`, jeton aléatoire, vérification d'`Origin`, aucune écoute sur d'autres interfaces |

## 5. Économie de contexte

Les agents ont un contexte limité. Le serveur renvoie l'essentiel et donne accès au reste à la demande.

- **Bodies volumineux :** au-delà de 16 Ko (réglable), le serveur renvoie le début du body, sa taille, sa structure (clés et types pour JSON, schéma inféré) et un **lien de ressource** `ufetch://history/{id}/body` pour lire la suite.
- **Filtrage côté serveur :** `send_request` et `get_history_entry` acceptent `select` (JSONPath ou jq) pour ne renvoyer que la partie utile de la réponse.
- **Listes paginées** (`cursor`) et résumés plutôt que des listes complètes.
- **Exécutions longues :** l'outil rend un `runId` tout de suite ; la progression passe par des notifications, sans appels répétés.

## 6. Ressources et prompts

**Ressources** (lecture, avec abonnement aux changements) :

| URI | Contenu |
|---|---|
| `ufetch://workspace` | Manifeste et arbre |
| `ufetch://requests/{id}` | Définition (YAML canonique) |
| `ufetch://automations/{id}` | Définition |
| `ufetch://environments/{name}` | Variables (secrets masqués) |
| `ufetch://history/{id}`, `ufetch://history/{id}/body` | Envoi passé, body complet par plages |
| `ufetch://runs/{id}/report` | Rapport d'exécution |
| `ufetch://specs/{name}` | Spec liée (P4) |

**Prompts** (modèles proposés à l'utilisateur dans son client) :
- `tester_endpoint` : écrire des tests pour une requête, à partir de réponses réelles ;
- `diagnostiquer_echec` : analyser un envoi en échec (historique, diff avec un envoi réussi, autre environnement) ;
- `creer_automatisation` : passer d'une description en langage naturel à un fichier `.auto.yaml` validé en `dryRun` ;
- `expliquer_reponse` : résumer une réponse volumineuse.

## 7. Implémentation

- Paramètres de l'app (catégorie « Serveur MCP », plan [09](09-parametres.md)) : activation, mode, port HTTP.

- Crate `uf-mcp`, au-dessus de la façade `uf-core` uniquement : aucune logique métier propre. Il utilise le **SDK Rust officiel MCP** (`rmcp`) et vise la version de la spécification MCP en vigueur au début de P3.
- Le binaire reste unique (`ufetch mcp`). Dans l'app, le même crate tourne dans le process Tauri.
- Filtre de masquage des secrets : un composant de `uf-core` partagé avec la console, l'historique et les rapports, et non un traitement propre à MCP.

## Critères d'acceptation

- [ ] Tests d'intégration avec un client MCP (`rmcp` client) contre le [backend de test](04-backend-de-test.md) : chaque outil, chaque mode de permission, stdio et HTTP.
- [ ] **Aucun secret dans aucune sortie** : test automatisé qui injecte des secrets connus (variables, jetons OAuth, extraits marqués `secret`) puis scanne toutes les réponses d'outils, notifications et ressources.
- [ ] Les accès refusés le sont vraiment : environnement protégé, méthode interdite en lecture seule, hôte hors liste, écriture en mode `execute`.
- [ ] Une réponse de 50 Mo renvoyée par `send_request` reste sous 16 Ko dans la sortie de l'outil, et la ressource `body` permet de la relire entièrement.
- [ ] Le serveur est validé par l'outil d'inspection officiel MCP (MCP Inspector) et fonctionne avec Claude Code et Claude Desktop.
- [ ] En mode HTTP, une requête sans jeton ou avec un `Origin` étranger est refusée.
