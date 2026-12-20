# 21 : Import / export (socle et formats principaux)

> Le pipeline commun d'import/export par l'IR, et les formats indispensables à l'alpha : Postman, Insomnia v4, Bruno, OpenAPI, HAR, cURL. Les autres formats sont le plan [34](34-import-export-etendu.md).

**Phase :** P1 · **Dépend de :** [03](03-format-fichiers.md), [10](10-gestionnaire-collections.md) · Chaque protocole ajoute ses formats dans son plan.

## 1. Tout passe par l'IR
```
fichier / URL / presse-papiers
      ▼
 détection du format (extension + inspection : « info._postman_id », « __export_format », « openapi », « log.entries »…)
      ▼
 parser spécifique ──► IR (uf-model) + rapport ──► aperçu dans l'UI ──► écriture (store)
                         └── `ext.<format>` : données sans équivalent, conservées pour un retour sans perte
```
- **Un module par format** dans `uf-convert` (traits `Importer` / `Exporter`).
- **Rapport systématique** : importés, convertis avec approximation, ignorés, avec leur emplacement. Affiché avant écriture ; `--strict` fait échouer le CLI au moindre élément ignoré.
- **Retour sans perte** via `ext.<format>`.
- **Import incrémental** : réimporter met à jour (id d'origine dans `ext`, sinon méthode + chemin + nom) au lieu de dupliquer.

## 2. Formats du plan
| Format | Import | Export | Remarques |
|---|:-:|:-:|---|
| **Postman Collection v2.1 / v2.0** | ✅ | ✅ | Fidélité maximale (scripts, auth, variables, exemples, descriptions) ; requêtes GraphQL → `.gql.yaml`, requêtes SOAP (enveloppe + SOAPAction) → `.soap.yaml` |
| Postman environnement / globales | ✅ | ✅ | |
| **Insomnia v4** (JSON/YAML) | ✅ | ✅ | Environnements et sous-environnements, cookies |
| **Bruno** (dossier `.bru`) | ✅ | ✅ | Parser `.bru` maison |
| **OpenAPI 3.0 / 3.1 / 3.2, Swagger 2.0** | ✅ | — | Fichier ou URL, `$ref` externes ; un dossier par tag, exemples depuis `examples`/`schema`, sécurité → auth. Export : plan 52 |
| Schéma GraphQL (SDL, introspection JSON) | ✅ | — | Dans `specs/` |
| **HAR 1.2** | ✅ | ✅ | Import depuis les DevTools ; export de l'historique |
| **cURL** | ✅ | ✅ | **Collage direct** dans la barre d'URL ; syntaxes bash, `cmd` (`^`) et PowerShell |
| Cookies Netscape | ✅ | ✅ | Plan 18 |

## 3. Correspondances délicates
### Variables
| Outil | Syntaxe | Vers l'IR |
|---|---|---|
| Postman, Bruno | `{{var}}`, `{{$randomEmail}}` | Identique, dynamiques natives |
| Insomnia | `{{ _.var }}`, balises `{% response … %}`, `{% faker %}`, `{% uuid %}` | `{{var}}` ; `response` devient un enchaînement (lecture de la dernière réponse de la requête cible) ; balises → variables dynamiques ; approximations au rapport |
| OpenAPI | `{server}` et variables de serveur | Variables de collection |

### Scripts
- Ils restent dans **leur dialecte d'origine** (`scripts.dialect: pm | bru | insomnia | jetbrains`) ; jamais réécrits sans le demander. Leur exécution (shims `pm`, `insomnia`, `bru`) arrive avec le plan 25.

### Authentification
basic, bearer, apikey, digest, oauth2, oauth1, awsv4, ntlm, hawk, edgegrid, asap, jwt, inherit : correspondances Postman / Insomnia / Bruno / OpenAPI ; ce qui n'a pas d'équivalent va dans `ext` avec une ligne au rapport.

### Autres
- Exemples ↔ `*.examples/` ; descriptions → `docs` ; ordre → clés `order` générées.
- Fichiers référencés avec un chemin d'une autre machine : signalés, l'app propose de les rattacher.
- Variables de collection Postman → `_folder.yaml`. Valeurs courantes non importées par défaut (`--with-current-values` → `overrides.yaml`, jamais un fichier commité).
- Variables de type secret, ou dont le nom évoque un secret : proposées en stockage dans le trousseau (plan 14).

## 4. Interfaces
- **UI :** menu « Importer », **glisser-déposer** de fichiers ou dossiers, **collage** (cURL, URL OpenAPI, JSON Postman) détecté automatiquement. Assistant : format → aperçu de l'arbre → rapport → cible (**nouvelle collection et nouveau dépôt**, ou dossier existant). « Exporter » par collection, dossier ou requête.
- **CLI** (avec le plan 33) : `ufetch import`, `ufetch export`, `ufetch convert`.

## 5. Assurance qualité
- **Corpus** `tests/corpus/<format>/` : exports réels anonymisés, collections publiques, cas limites (Unicode, bodies binaires, 5 000 requêtes, 10 niveaux de dossiers, toutes les auth).
- **Allers-retours** `format → IR → format` sémantiquement identiques ; `A → IR → B → IR` préserve ce que B sait représenter ; `proptest` IR → export → import.
- **Exécution** des collections du corpus contre le backend de test.
- Chaque bug de compatibilité signalé ajoute un fichier au corpus.

## Backend de test
`GET /openapi.json` : spec OpenAPI 3.1 du backend lui-même, pour l'import de bout en bout ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Une collection Postman réelle de plus de 500 requêtes s'importe, et ses requêtes sans script donnent les mêmes résultats que dans Postman.
- [ ] Spec du backend importée → requêtes qui passent sans retouche.
- [ ] Allers-retours sans perte sur tout le corpus des formats du plan.
- [ ] Chaque parser résiste au fuzzing (nightly).
