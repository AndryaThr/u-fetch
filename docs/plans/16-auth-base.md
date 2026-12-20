# 16 : Authentification de base

> Les authentifications simples, héritables collection → dossier → requête comme dans Postman. Les auth avancées sont le plan [28](28-auth-avancee.md).

**Phase :** P1 · **Dépend de :** [13](13-editeur-requete-http.md), [14](14-variables-environnements.md)

## Périmètre
- **No auth, Inherit, API Key** (header ou query), **Bearer**, **Basic**, **Digest** (natif libcurl).
- Héritage : `auth.type: inherit` remonte jusqu'au premier `_folder.yaml` qui définit une auth. L'éditeur affiche l'auth effective et sa provenance.
- L'auth est appliquée **après** la résolution des variables (signatures calculées sur les valeurs finales).
- Trait interne `AuthScheme` (un module par type), réutilisé par le plan 28 puis par les plugins WASM (plan 64).
- Headers d'auth masqués dans l'historique et la console si la valeur vient d'un secret.

## Backend de test
`/basic-auth/:user/:pass`, `/bearer`, `/api-key`, `/digest-auth/:user/:pass` ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Chaque type passe contre sa route du backend de test ; un mauvais identifiant donne 401.
- [ ] L'héritage sur trois niveaux est correct et la provenance affichée.
