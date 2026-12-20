# 56 : Documentation d'API générée

**Phase** P4 · **Statut** à faire · **Dépend de** 53

## But
Site HTML statique et autonome généré depuis une collection (requêtes, exemples, snippets, auth, GraphQL, SOAP, temps réel), sans aucune ressource distante.

## À construire
- `crates/uf-convert/src/docs/` (portable : produit une liste de fichiers `(chemin, octets)`, écrite par `uf-core`).
- Contenu : `docs` Markdown des collections, dossiers et requêtes (rendu `pulldown-cmark`, HTML assaini avec `ammonia`) ; exemples de requêtes et réponses ; snippets (plan 23, secrets remplacés) ; auth attendue (type, pas de valeur).
- GraphQL : schéma (types, champs, arguments, doc). SOAP : opérations, messages, types du WSDL. Temps réel : messages d'exemple.
- Gabarit HTML/CSS/JS embarqué dans le binaire (`include_str!`), thème clair/sombre, recherche côté client (index JSON généré + petit moteur en JS embarqué). Aucune URL `http(s)://` dans les sorties, sauf les URL d'API documentées affichées en texte.
- Secrets jamais inclus (filtre `mask` du plan 15 + variables secrètes absentes).
- `ufetch docs ./mon-api -o site/` (plan 34) ; export depuis l'UI.

## Tests
- Site généré pour la collection du backend : toutes les requêtes présentes.
- Hors ligne : ouvrir le site dans Playwright avec le réseau bloqué (route interceptée) : zéro requête sortante ; ou analyse statique des fichiers (aucune ressource distante).

## Critères d'acceptation
- [ ] Le site généré pour la collection du backend s'ouvre hors ligne et contient toutes les requêtes.
- [ ] Aucune requête réseau à l'ouverture du site (vérifié).
