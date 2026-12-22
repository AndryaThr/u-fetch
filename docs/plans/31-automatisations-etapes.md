# 31 : Automatisations : étapes, passage des sorties, temps

**Phase** P2 · **Statut** fait (sauf CLI, export et banc, voir « Reste ») · **Dépend de** 26, 30 · **Suite** 32 (boucles), 33 (pagination, sorties)

## But
Fichier `*.auto.yaml` : requêtes complètes exécutées dans l'ordre, sorties des précédentes injectées dans les suivantes, délai entre requêtes, timeout par requête, erreurs, `reauth`. Exécutable dans l'app et par `ufetch run`.

## Cas de référence (complété par 32 et 33)
Login → jeton ; `GET /products?page=N` avec ce jeton jusqu'à la dernière page, 2 s entre deux appels ; tous les produits dans `exports/produits.csv`.

```yaml
# automations/export-produits.auto.yaml
format: 1
id: 01JFR0AB12CD34EF56GH78JK90
name: Export du catalogue produits
inputs:
  - name: pageSize
    default: "100"
defaults:
  delayMs: 2000          # entre la fin d'une requête et le début de la suivante
  timeoutMs: 15000       # durée max d'une requête
  onError: stop          # stop | continue
steps:
  - id: login
    request: 01JFQ5LOGIN000000000000000   # auth/login  (commentaire tenu à jour par l'émetteur)
    extract:
      token: { from: body, path: $.access_token, secret: true }
  - id: products
    request: 01JFQ5PRODUCTS0000000000000
    with:
      authToken: "{{steps.login.token}}"
      pageSize: "{{inputs.pageSize}}"
    paginate: { type: page, param: page, start: 1, maxPages: 500,
                stopWhen: "{{ len(steps.products.page.body.$.items) == 0 }}" }   # plan 33
    collect: $.items[*]
    reauth: { onStatus: [401], rerun: login }
outputs:                                                                         # plan 33
  - { from: steps.products.collected, file: exports/produits.csv, format: csv }
```

## Spécification

### Étapes (séquentielles, ordre du fichier)
| Forme | Syntaxe |
|---|---|
| Référence | `request: <ULID>` + `override:` facultatif (n'importe quelle partie de la requête : méthode, URL, params, headers, body, auth, réglages, scripts, tests ; fusion champ par champ, listes fusionnées par `name`) |
| Requête intégrée | `http:` (même schéma qu'un `.req.yaml`) ; plus tard `graphql:`, `soap:`, `ws:`, `sse:`, `grpc:`, `mqtt:`, `mcp:` |
| Groupe | `group: { steps: [...] }` (plan 32) |

Champs communs d'étape : `id` (unique), `if`, `extract`, `with`, `delayMs`, `delayBeforeMs`, `timeoutMs`, `connectTimeoutMs`, `rateLimit`, `onError`, `expect`, `retry`, `reauth`, `saveTo`. Auth héritée du dossier de la requête référencée.

### Sorties et injection
- Références : `{{steps.<id>.<extrait>}}`, `{{steps.<id>.status}}`, `.durationMs`, `.headers.<Nom>`, `.body`, `{{inputs.<nom>}}`. Scripts : `uf.steps.<id>.<extrait>`, `uf.output(nom, valeur)`.
- Extracteurs : `{ from: body, path: <JSONPath> }` ou `xpath`, `{ from: header, name }`, `{ from: cookie, name }`, `{ from: status }`, `{ from: regex, pattern, group }`, `{ from: script, code }` ; options `default` (sinon valeur absente = échec de l'étape), `secret` (masquée partout), `saveTo: environment` (seul moyen d'écrire dans l'environnement).
- `with` : variables visibles **pendant l'étape seulement**, au-dessus de toutes les portées sauf les variables locales des scripts.

### Expressions (`if`, `stopWhen`, `until`, `while`, `breakWhen`)
Langage minimal évalué en Rust, sans QuickJS : littéraux, références `steps.…`/`inputs.…`/`loop.…`, JSONPath (`body.$.items`), `== != < <= > >=`, `&& || !`, `len()`, `contains()`, `empty()`. Écrit entre `{{ … }}`.

### Temps
| Réglage | Niveau | Effet |
|---|---|---|
| `delayMs` | défaut, étape | fixe ou `{ min, max }` aléatoire ; respecte un `Retry-After` plus long |
| `delayBeforeMs` | étape | attente supplémentaire avant cette étape |
| `timeoutMs`, `connectTimeoutMs` | défaut, étape | `CURLOPT_TIMEOUT_MS`, `CURLOPT_CONNECTTIMEOUT_MS` ; dépassement = statut `timeout` |
| `maxDurationMs` | automatisation | arrêt propre, sorties déjà collectées écrites |
| `rateLimit` | défaut, étape | `{ requests: 10, perSeconds: 60 }` |

### Erreurs
- `onError: stop | continue` ; échec = erreur réseau, timeout, test échoué, extracteur obligatoire vide, `expect` non respecté.
- `expect: { status: [200, 201] }` (même évaluation que le plan 27).
- `retry: { max: 3, backoffMs: 1000, factor: 2, onStatus: [429, 502, 503, 504], onTimeout: true }`.
- `reauth: { onStatus: [401], rerun: <étape> }` : relance l'étape de login, met à jour ses sorties, rejoue la requête (une fois par requête).

## À construire
- `crates/uf-model/src/automation.rs` : `record!` `Automation`, `Input`, `Defaults`, `Step` (enum interne Référence / Http / Group selon la clé présente), `Extractor`, `Retry`, `Reauth`, `RateLimit`, `Delay`. `Kind::Automation` (`automations/*.auto.yaml`), corpus canonique, schéma `automation.schema.json`.
- `crates/uf-runner/src/expr.rs` : parseur + évaluateur d'expressions (portable), tests de table.
- `crates/uf-runner/src/automation.rs` : exécuteur séquentiel sur le trait `Executor` (plan 30) ; délais par `tokio::time::sleep` annulables (ou horloge monotone + `park_timeout`) ; contexte `steps`/`inputs` ; masquage des extraits `secret` (plan 15) dans événements, rapports, historique. Chaque exécution enregistrée dans l'historique et comparable à la précédente.
- Événements : `AutoEvent::{StepStarted, Waiting { until }, StepDone { status, duration, extracts (masqués) }, Failed, Finished}`.
- UI `packages/ui/src/automation/` : éditeur en liste (glisser-déposer depuis l'arbre ; l'éditeur d'étape réutilise l'éditeur de requête + onglets Extraire, Temps ; clic sur une valeur de réponse = extracteur), « Détacher » (référence → `http:`) et « Ajouter à la collection » (inverse) ; chronologie en direct (état, durée, compte à rebours) ; lancer, pause, reprise, arrêt, pas à pas, relancer depuis l'étape N avec les sorties mémorisées.
- CLI (plan 34) : `ufetch run <fichier.auto.yaml> -e --env-var --input nom=valeur --delay --timeout --from-step -n -d --reporters` ; une étape = un cas de test ; code non nul si une étape échoue.
- Export Postman/Bruno (plan 22/35) : dossier ordonné + scripts générés (`pm.collectionVariables.set`, `bru.setVar`) ; délai → `--delay-request`.

## Backend de test
Login, jetons à durée réglable (`tokenTtlMs`), 429 + `Retry-After` (`rateLimit` d'admin), pannes ciblées (`/__admin/faults`), `/delay/:ms` : existent ou arrivent aux plans 04 et 14. Horodatage serveur du journal pour mesurer les délais.

## Banc
`automation/delay_precision` : écart entre délai configuré et mesuré côté serveur (journal `receivedAt`) ; budget 50 ms.

## Critères d'acceptation
- [x] Une étape `http:` et une étape référencée avec `override` émettent exactement la même requête que la requête seule (journal du backend).
- [x] Délais : écart < 50 ms entre configuré et mesuré côté serveur.
- [x] Un timeout par requête interrompt la requête au-delà de la limite et respecte `onError`.
- [x] `reauth` relance le login sur un 401 simulé et reprend la requête.
- [x] Aucun secret extrait n'apparaît dans les rapports, les logs ou l'historique.

Tests : `crates/uf-core/tests/automation.rs`, contre le backend réel. Délais mesurés sur le poste de développement : 414 ms pour 400, 621 ms pour 600.

## Réalisé
- `crates/uf-runner/src/{expr,extract,automation}.rs` : portables (compilent en `wasm32`), hôte injecté par le trait `StepExecutor`. `crates/uf-core/src/automation.rs` le branche sur `Pipeline`, donc sur le même envoi que l'éditeur.
- Ordre de fusion d'une étape, du plus faible au plus fort : fichier de requête (ou `http:`), `defaults`, `override`, champs de l'étape. Dans un `override`, `null` retire un champ ; un élément de liste ne se retire pas, il se désactive (`enabled: false`).
- Une étape `http:` hérite de la racine de la collection. « Détacher » copie donc l'auth effective de la requête.
- Collection non approuvée : une étape dont un script (propre ou hérité) devrait s'exécuter échoue avec une erreur explicite.
- `saveTo: environment` : variable déclarée secrète → trousseau ; valeur extraite secrète vers une variable qui ne l'est pas → refusé.
- Masquage : valeur brute et formes encodées (URL, formulaire, JSON), avant l'écriture dans l'historique. Le jar de cookies garde les cookies reçus tels quels, comme pour tout envoi : un jeton que le serveur rend aussi en cookie s'y trouve en clair (`cookieJar: false` l'évite).
- Rapports : table locale `automation_runs`, 20 derniers par automatisation. Les sorties mémorisées pour « Lancer depuis cette étape » restent en mémoire et disparaissent avec l'app.
- `AutoEvent::Failed` est fondu dans `StepDone` (état et erreur).
- Clés des plans 32 et 33 (`group`, `paginate`, `collect`, `outputs`…) : conservées dans le fichier, refusées à l'exécution (`automation-unsupported`).

## Reste
- `ufetch run <fichier.auto.yaml>` : plan 34.
- Export Postman / Bruno : plans 22 et 35.
- Banc `automation/delay_precision` : plan 65 (la précision est déjà vérifiée par un test).
- Commentaire YAML du nom de la requête référencée : l'émetteur ne garde que l'en-tête du fichier.
