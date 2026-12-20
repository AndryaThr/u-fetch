# 56 : Documentation d'API générée

> Un site HTML statique et autonome, généré depuis la collection : requêtes, exemples, schéma GraphQL, opérations WSDL, requêtes temps réel.

**Phase :** P4 · **Dépend de :** [53](53-openapi-spec.md)

## Périmètre
- `ufetch docs ./mon-api -o site/` et export depuis l'UI.
- Contenu : champ `docs` (Markdown) des collections, dossiers et requêtes ; exemples de requêtes et de réponses ; snippets de code (plan 23) ; auth attendue.
- GraphQL : documentation du schéma. SOAP : opérations, messages et types du WSDL. Temps réel : messages d'exemple.
- Site **autonome** : un dossier HTML sans aucune ressource distante, recherche côté client, thèmes clair et sombre.
- Secrets jamais inclus.

## Critères d'acceptation
- [ ] Le site généré pour la collection du backend s'ouvre hors ligne et contient toutes les requêtes.
- [ ] Aucune requête réseau à l'ouverture du site (vérifié).
