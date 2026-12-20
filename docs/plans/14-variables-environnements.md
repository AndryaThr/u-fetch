# 14 : Variables et environnements

> Toutes les portées de variables de Postman, les variables dynamiques, et une résolution **visible** : on voit toujours d'où vient une valeur.

**Phase :** P1 · **Dépend de :** [03](03-format-fichiers.md), [13](13-editeur-requete-http.md) · **Suite :** [15 Secrets](15-secrets.md)

## Périmètre
### Portées et priorité
Globales (locales à l'utilisateur, [11](11-gestionnaire-collections.md#3-stockage)), collection (`_folder.yaml` racine), environnement (`environments/*.yaml`), données (runner, plan 30), locales (scripts, plan 26). Même ordre de priorité que Postman.

### Valeur initiale et valeur courante
| Donnée | Où | Commité |
|---|---|---|
| Nom + valeur partagée | `environments/*.yaml`, `_folder.yaml` | Oui |
| « Valeur courante » (écrasée par l'utilisateur ou un script) | `.ufetch/overrides.yaml` | Non |
| Valeur secrète | Voir [15](15-secrets.md) | Non |

### Environnements
- Sélecteur d'environnement actif, couleur par environnement ; environnement **protégé** (confirmation avant envoi, paramètre `confirmations`).
- Éditeur tabulaire : nom, valeur initiale, valeur courante, secret, description.

### Templates et variables dynamiques
- Syntaxe `{{nom}}` partout (URL, headers, body, auth, réglages).
- `{{$guid}}`, `{{$timestamp}}`, `{{$isoTimestamp}}`, `{{$randomInt}}` et **tous les `$random*` de Postman**, générés hors ligne (données faker embarquées).
- En CI : `UFETCH_VAR_<nom>=…` ou `--env-var nom=valeur` (plan 34).

### Résolution visible et lint
- Au survol d'une variable : valeur résolue **et portée d'origine** (« `baseUrl` ← env *staging* »).
- Variables non définies soulignées.
- **Panneau de diagnostics** de la collection : variables non définies, auth incohérentes, URL en dur alors qu'une variable existe, secrets en clair.

## Backend de test
`POST /auth/login` (jeton + cookie `session`), `GET /auth/me`, `GET /products?page=&size=` protégé ([04](04-backend-de-test.md)) : enchaînement manuel login → produits avec une variable.

## Critères d'acceptation
- [ ] L'ordre de priorité des portées est identique à Postman (tests sur un corpus de cas).
- [ ] Les valeurs courantes ne sont jamais écrites dans un fichier commité.
- [ ] Chaque `$random*` de Postman est supporté (liste testée).
- [ ] Le survol affiche la bonne portée d'origine ; le lint signale les variables non définies.
