# 30 : Automatisations : étapes, passage des sorties, temps

> Lancer des requêtes **complètes** dans l'ordre, en passant **les sorties des requêtes précédentes en paramètres** aux suivantes, avec un **délai entre deux requêtes** et un **timeout par requête**. Les boucles sont le plan [31](31-automatisations-boucles.md), la pagination et les fichiers de sortie le plan [32](32-automatisations-pagination-sorties.md).

**Phase :** P2 · **Dépend de :** [25](25-scripts-pm.md), [29](29-runner.md)

## 1. Cas de référence (complété par les plans 31 et 32)
> Récupérer tout le catalogue d'une API : `POST /auth/login` → jeton ; `GET /products?page=N` avec ce jeton, page après page jusqu'à la dernière, **2 secondes** entre deux appels ; écrire tous les produits dans `exports/produits.csv`.

```yaml
# automations/export-produits.auto.yaml
format: 1
id: 01JFR0AB12CD34EF56GH78JK90
name: Export du catalogue produits
inputs:                           # paramètres, modifiables au lancement
  - name: pageSize
    default: "100"
defaults:                         # valeurs par défaut de toutes les étapes
  delayMs: 2000                   # attente entre deux requêtes successives
  timeoutMs: 15000                # durée max d'une requête
  onError: stop                   # stop | continue
steps:
  - id: login
    request: 01JFQ5LOGIN000000000000000   # auth/login
    extract:
      token: { from: body, path: $.access_token, secret: true }
  - id: products
    request: 01JFQ5PRODUCTS0000000000000  # catalogue/list-products
    with:
      authToken: "{{steps.login.token}}"
      pageSize: "{{inputs.pageSize}}"
    paginate: { type: page, param: page, start: 1, maxPages: 500,
                stopWhen: "{{ len(steps.products.page.body.$.items) == 0 }}" }   # plan 32
    collect: $.items[*]
    reauth: { onStatus: [401], rerun: login }
outputs:                                                                         # plan 32
  - { from: steps.products.collected, file: exports/produits.csv, format: csv }
```
La requête `list-products` reste une requête normale de la collection, envoyable seule ; l'automatisation n'en fournit que les valeurs.

## 2. Étapes : chaque étape est une requête complète
Exécution **séquentielle, dans l'ordre du fichier**. Une étape a **exactement les paramètres d'une requête**, plus ses réglages d'automatisation.

| Forme | Syntaxe | Usage |
|---|---|---|
| **Référence** | `request: <id>` + `override:` facultatif | Réutilise une requête ; `override` modifie **n'importe quelle partie** (méthode, URL, params, headers, body, auth, réglages, scripts, tests), fusion champ par champ, listes par nom |
| **Requête intégrée** | `http:` (puis `graphql:`, `soap:`, `ws:`, `sse:`, `grpc:`, `mqtt:`, `mcp:` avec leurs plans) | Même schéma que le fichier du type correspondant |
| **Groupe** | `group:` + `steps:` | Sous-liste d'étapes, pour boucler sur plusieurs requêtes (plan 31) |

Une étape accepte : méthode et URL, path/query params, headers, tous les bodies, toutes les auth (héritage du dossier de la requête référencée), scripts et tests, **tous les réglages** (timeouts, redirections, TLS, version HTTP, certificat client, proxy, cookie jar, encodage).

```yaml
  - id: login
    http:
      method: POST
      url: "{{baseUrl}}/auth/login"
      body: { type: json, content: '{ "username": "{{user}}", "password": "{{password}}" }' }
      settings: { timeoutMs: 5000, followRedirects: false }
    extract:
      token: { from: body, path: $.access_token, secret: true }
  - id: export
    request: 01JFQ5PRODUCTS0000000000000
    override:
      headers: [ { name: Accept, value: text/csv } ]
      settings: { httpVersion: http2 }
```
- Référence par **id** : renommer ou déplacer ne casse rien ; l'émetteur tient à jour le commentaire `# chemin`.
- L'**éditeur d'étape est l'éditeur de requête**, avec les onglets Extraire, Temps (puis Boucle, Pagination, Sorties). « Détacher » copie la requête référencée en requête intégrée ; « Ajouter à la collection » fait l'inverse.
- Étape conditionnelle : `if: "{{ steps.login.status == 200 }}"`.

## 3. Passage des sorties
| Source | Syntaxe |
|---|---|
| Valeur extraite | `{{steps.login.token}}` |
| Statut, durée, header, body | `{{steps.login.status}}`, `{{steps.login.durationMs}}`, `{{steps.login.headers.Set-Cookie}}`, `{{steps.login.body}}` |
| Paramètres | `{{inputs.pageSize}}` |
| Depuis un script | `uf.steps.login.token` ; `uf.output("nom", valeur)` crée une sortie |

**Extracteurs** : `body` + `path` (JSONPath) ou `xpath` ; `header` ; `cookie` ; `status` ; `regex` (groupe de capture) ; `script`. Options `default` (sinon valeur absente = erreur d'étape) et `secret` (masquée partout).

**Injection** (`with`) : variables visibles **uniquement pendant l'étape**, prioritaires sur toutes les portées sauf les variables locales des scripts. Les extraits ne modifient **jamais** l'environnement, sauf `saveTo: environment` explicite.

**Expressions** (`if`, `stopWhen`, `until`) : langage minimal (comparaisons, `&&`, `||`, `len()`, JSONPath) évalué en Rust, sans QuickJS.

## 4. Temps
| Réglage | Niveau | Effet |
|---|---|---|
| `delayMs` | défaut, étape | Attente **entre la fin d'une requête et le début de la suivante**. Fixe ou aléatoire (`{ min: 1000, max: 3000 }`) |
| `delayBeforeMs` | étape | Attente supplémentaire avant cette étape seulement |
| `timeoutMs` | défaut, étape | Durée max **d'une requête** (`CURLOPT_TIMEOUT_MS`) ; au-delà, statut `timeout` |
| `connectTimeoutMs` | défaut, étape | Limite séparée pour la connexion |
| `maxDurationMs` | automatisation | Garde-fou global ; arrêt propre, sorties déjà collectées écrites |
| `rateLimit` | défaut, étape | `{ requests: 10, perSeconds: 60 }` |

Le délai respecte un `Retry-After` plus long ; le compte à rebours s'affiche.

## 5. Erreurs
| Réglage | Effet |
|---|---|
| `onError: stop \| continue` | Échec = erreur réseau, timeout, test échoué ou extracteur obligatoire vide |
| `expect` | `expect: { status: [200, 201] }` |
| `retry` | `{ max: 3, backoffMs: 1000, factor: 2, onStatus: [429, 502, 503, 504], onTimeout: true }` |
| `reauth` | `{ onStatus: [401], rerun: <étape> }` : relance le login, met à jour ses sorties, rejoue la requête (une fois par requête) |

## 6. Exécution
- **UI :** éditeur en liste (glisser-déposer depuis l'arbre ; **clic sur une valeur de la réponse** pour créer un extracteur) ; **chronologie en direct** (état, durée, compte à rebours, extraits avec secrets masqués) ; lancer, pause, reprise, arrêt, **pas à pas**, **relancer à partir de l'étape N** avec les sorties mémorisées.
- **CLI :** `ufetch run <fichier.auto.yaml>` avec `-e`, `--env-var`, `--input nom=valeur`, `--delay`, `--timeout`, `--from-step`, `-n`, `-d`, `--reporters` (chaque étape = un cas de test). Code de sortie non nul si une étape échoue.
- **Moteur** (`uf-runner`) : exécuteur asynchrone séquentiel sur le pipeline d'envoi (connexions réutilisées) ; délais `tokio::time::sleep` annulables ; chaque exécution est enregistrée dans l'historique et comparable à la précédente.
- **Export vers Postman/Bruno** : dossier ordonné + scripts générés (`pm.collectionVariables.set`, `bru.setVar`) ; le délai devient `--delay-request`. Une collection Postman qui enchaîne avec `setNextRequest` reste exécutable telle quelle par le runner.

## Backend de test
Login, jetons à durée réglable, 429 + `Retry-After`, pannes ciblées, `/delay` ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Une étape `http:` et une étape référencée avec `override` émettent exactement la même requête que la requête seule (journal du backend).
- [ ] Délais : écart < 20 ms entre configuré et mesuré côté serveur.
- [ ] Un timeout par requête interrompt la requête au-delà de la limite et respecte `onError`.
- [ ] `reauth` relance le login sur un 401 simulé et reprend la requête.
- [ ] Aucun secret extrait n'apparaît dans les rapports, les logs ou l'historique.
