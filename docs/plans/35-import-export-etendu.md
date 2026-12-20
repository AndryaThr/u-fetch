# 35 : Import / export étendu

> Les autres formats des outils du même genre, sur le pipeline du plan [22](22-import-export-socle.md), et la conversion des scripts entre dialectes.

**Phase :** P2 + lot P5 · **Dépend de :** [22](22-import-export-socle.md), [26](26-scripts-pm.md)

## Formats
| Format | Import | Export | Remarques |
|---|:-:|:-:|---|
| Postman Collection v1 | ✅ | — | Ancien format |
| Postman dump complet (export de compte, zip) | ✅ | — | Plusieurs collections → plusieurs collections u-fetch (un dépôt chacune) |
| **Insomnia v5** (YAML) | ✅ | ✅ | |
| Bruno YAML (OpenCollection) | ✅ | ✅ | Selon l'état du format au moment de l'implémentation |
| **Hoppscotch** | ✅ | ✅ | `<<var>>` (anciennes versions) → `{{var}}` |
| Thunder Client | ✅ | — | |
| HTTPie | ✅ | ✅ | |
| **`.http` / `.rest`** (JetBrains, VS Code REST Client) + `http-client.env.json` | ✅ | ✅ | Séparateurs `###`, `{{$uuid}}`, `{{$randomInt min max}}`, méthode `GRAPHQL` ; scripts `> {% %}` → post-response (dialecte `jetbrains`) |
| **Lot P5** : Paw / RapidAPI, RAML 1.0 | ✅ | — | Faible priorité |

Les formats propres à un protocole sont livrés par son plan : AsyncAPI et requêtes temps réel (plans 41 à 44), Altair et SDL en export (plan 45), WSDL et SoapUI (plan 46), `.proto` (plan 47), Yaak (plan 41), OpenAPI en export (plan 53), k6 (plan 62).

## Conversion des scripts
- À l'export vers Bruno ou `.http`, une **transformation d'AST** (`oxc`) traduit les appels `pm.*` mécaniques (`pm.environment.set` → `bru.setEnvVar`, `pm.response.json()` → `res.getBody()`…). Les appels non traduisibles restent intacts et figurent au rapport.
- Conversion explicite d'un dialecte à l'autre dans l'UI (« convertir ce script en `pm` »), jamais implicite.
- Les automatisations exportées vers Postman ou Bruno deviennent un dossier ordonné avec des scripts générés (plan 31).

## Critères d'acceptation
- [ ] Allers-retours sans perte sur le corpus de chaque format exportable.
- [ ] Un export Postman v2.1 → Bruno → u-fetch conserve requêtes, auth, variables et exemples ; les scripts non traduisibles sont listés.
- [ ] Un fichier `.http` JetBrains avec scripts s'exécute dans u-fetch avec les mêmes résultats.
