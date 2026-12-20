# 34 : CLI `ufetch` et profils

> Un binaire unique, `ufetch`, sur **le même moteur** que l'app. Chaque commande peut être pilotée par des **profils JSON ou YAML** dont les clés sont **exactement les noms des options**. Fonctionnement repris du CLI de turbodl : profils, `configure`, JSON Schema, aucun secret dans les profils, documentation synchronisée par un test.

**Phase :** P2 · **Dépend de :** [30](30-runner.md), [31](31-automatisations-etapes.md), [22](22-import-export-socle.md) · Les plans 52 (`mcp`), 55 (`mock`), 56 (`docs`), 57 (`schedule`), 62 (`load`) et 67 (`serve`) ajoutent leur commande.

## 1. Commandes livrées par ce plan
| Commande | Rôle |
|---|---|
| `ufetch send <requête>` | Envoie une requête (de la collection, ou un fichier `.req.yaml`, `.gql.yaml`…) et affiche la réponse |
| `ufetch run <cible>` | Collection, dossier, **collection Postman directement** (remplaçant de Newman), ou automatisation `.auto.yaml` ; rapports. Options proches de Newman : `-e`, `-g`, `-d`, `-n`, `--bail`, `--reporters`, `--timeout-request`, `-k`, `--export-environment` |
| `ufetch import` / `export` / `convert` | Import/export (plans 22, 35) |
| `ufetch fmt [--check]` | Forme canonique ([03](03-format-fichiers.md)) |
| `ufetch migrate` | Réécrit la collection au format courant |
| `ufetch scan` | Détection de secrets (plan 38) |
| `ufetch configure <profil>` | Écrit un profil validé (§3) |
| `ufetch settings` | `list|get|set|reset|edit|path` ([09](09-parametres.md)) |
| `ufetch collections` | `list`, `add`, `new`, `clone <url>`, `remove`, `fav`/`unfav`, `tag`, `export`/`import` de la liste ([11](11-gestionnaire-collections.md)). Les autres commandes acceptent le nom d'une collection à la place d'un chemin |
| `ufetch completions <shell>` | bash, zsh, fish, PowerShell |

## 2. Profils
Un **profil** est un fichier JSON ou YAML dont les clés sont les **noms longs des options**, sans `--`, en kebab-case.

```bash
ufetch run ./mon-api --environment staging --iterations 3 --delay-request 500 \
  --timeout-request 10000 --reporters cli,junit --reporter-junit-export out/junit.xml --bail
```
équivaut à :
```yaml
# ci.profile.yaml
$schema: ./profile.schema.json
command: run                          # facultatif : permet `ufetch -p ci.profile.yaml` seul
target: ./mon-api                     # argument positionnel, nommé comme dans l'aide
environment: staging
iterations: 3
delay-request: 500
timeout-request: 10000
reporters: [cli, junit]
reporter-junit-export: out/junit.xml
bail: true
```
```bash
ufetch run -p ci.profile.yaml
ufetch -p ci.profile.yaml                     # la commande vient du profil
ufetch run -p ci.profile.yaml --iterations 1  # la ligne de commande l'emporte
ufetch run -p default                         # nom court → <config>/profiles/default.profile.yaml
```

### Règles
- JSON ou YAML (sous-ensemble strict du format de stockage), détecté par l'extension.
- Option répétable → liste ; drapeau → booléen ; options clé=valeur (`--env-var k=v`, `--header`) → objet.
- **Priorité** (du plus fort au plus faible) : ligne de commande ; variables `UFETCH_<OPTION>` ; profils `-p` (fusionnés de gauche à droite) ; profil par défaut de l'utilisateur ; paramètres de l'application ; défauts intégrés.
- **Validation stricte** avant tout envoi : clé inconnue, type invalide ou option absente de la commande → fichier, ligne et suggestion (« `timeout-requests` : vouliez-vous dire `timeout-request` ? »).
- **Aucun secret dans un profil** : seulement des références (`--env-var-from-env apiKey=API_KEY`, `--password-env`). Une valeur qui ressemble à un secret déclenche une erreur, comme dans turbodl.
- Chemins relatifs au fichier de profil ; `~` accepté.

### JSON Schema
`profile.schema.json` est **généré depuis les définitions des options** (`clap` + `schemars`) au build, installé dans `schemas/` et publié sur le site : il ne peut pas diverger des options réelles.

## 3. `ufetch configure`
```bash
ufetch configure ci.profile.yaml --command run --environment staging --reporters cli,junit
ufetch configure ci.profile.yaml --from default --iterations 5
ufetch configure --default --timeout-request 15000
```
Récapitulatif affiché ; format de sortie selon l'extension.

## 4. Sorties et codes de retour
| Élément | Détail |
|---|---|
| Sortie humaine | Couleurs et tableaux en terminal interactif ; `NO_COLOR`, `--no-color`, `--quiet`, `--verbose` |
| Sortie machine | `--output json` (ou `jsonl`) sur stdout, logs sur stderr |
| Codes de retour | `0` succès ; `1` échec d'exécution ou tests ; `2` profil ou options invalides (comme turbodl) ; `130` Ctrl+C |
| Langue | `--lang en\|fr\|es`, sinon paramètre de l'application, sinon système |

## 5. Documentation synchronisée
- Une page par commande sur le site, **chaque option longue**, dans les trois langues.
- Test **`docs_sync`** (comme turbodl) : lance `ufetch <commande> --help`, extrait les options, échoue si l'une manque dans une langue.
- Les exemples de profils de la doc sont validés contre le schéma par `cargo xtask check`.

## 6. Distribution
- Installé avec l'app, ajouté au `PATH` sur option (plan 24).
- Livré aussi seul : `cargo xtask package` produit `ufetch-cli-<version>-windows-x64.zip` et `ufetch-cli-<version>-linux-x64-musl.tar.gz` (statique), et un `Dockerfile` (Alpine/musl et distroless) construit en local. La publication (GitHub Releases, `ghcr.io`) est le plan [70](70-release-publication.md).

## Critères d'acceptation
- [ ] Pour chaque commande : options, profil JSON et profil YAML produisent exactement le même résultat (tests générés depuis la liste des options).
- [ ] Ordre de priorité et fusion de profils couverts par des tests.
- [ ] Clé inconnue ou secret dans un profil : code 2 et message qui pointe la ligne.
- [ ] `profile.schema.json` régénéré au build ; `cargo xtask check` échoue s'il diffère.
- [ ] `docs_sync` passe en en, fr et es.
- [ ] Binaire < 20 Mo, sans dépendance à l'exécution (musl sous Linux).
