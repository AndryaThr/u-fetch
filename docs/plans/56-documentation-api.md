# 56 : Documentation d'API générée

**Phase** P4 · **Statut** fait (Windows et Linux) · **Dépend de** 53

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
- [x] Le site généré pour la collection du backend s'ouvre hors ligne et contient toutes les requêtes. *(`crates/uf-core/tests/docs.rs` : toutes les requêtes importées + une requête manuelle, docs, snippets et exemples présents ; Windows et Linux)*
- [x] Aucune requête réseau à l'ouverture du site (vérifié). *(`uf_convert::docs::remote_references` vide + CSP `default-src 'none'` dans la page ; l'ouverture réelle dans Playwright n'est pas faite)*

## Réalisé
- `uf-convert::docs` : `Site`/`Page`, `render` (index.html autonome + search-index.json), Markdown `pulldown-cmark` + `ammonia`, assets `include_str!` (site.html, style.css, search.js), CSP stricte, recherche JS sur index embarqué.
- `uf-core::docs` : pages collection, dossiers documentés, requêtes (méthode, URL, en-têtes, paramètres, corps, docs), auth par type, extraits de code `curl`/`fetch`/`python-requests` avec variables conservées, exemples de réponse, GraphQL (requête, variables, SDL), SOAP (opérations du WSDL, enveloppe), WebSocket (messages), en-têtes sensibles masqués (`Authorization`, cookies, clés…).
- CLI : `ufetch docs [cible] [-o dossier]` + aide en/fr/es et pages `apps/docs/content/*/docs/cli/docs.md`.
- Export depuis l'UI : format « Documentation (site HTML) » du dialogue d'export, dans un nouveau dossier.
- Secrets : en-têtes sensibles masqués par nom, et toute valeur secrète connue (tous environnements, variables globales, jetons OAuth 2) masquée partout, exemples compris (`variables::collection_secrets`, partagé avec le serveur MCP).
- Reste : pas de vérification Playwright (analyse statique seulement).
