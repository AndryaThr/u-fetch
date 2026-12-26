# 83 : Version web réduite à l'essentiel

**Phase** P9 · **Statut** à faire · **Dépend de** 66, 67, 78, 84 · Issu du plan 78

## But
Une version web simple : envoyer une requête, gérer ses variables et son authentification. Le reste est dans l'application de bureau.

## À faire
Remplace le premier point du lot D du plan 78 : le web ne montre plus les fonctions avancées pour les expliquer, il ne les montre plus.

- [x] Gardé : collections et dossiers, requêtes HTTP (méthode, URL, paramètres, en-têtes, body), authentification, variables et environnements, réponse (corps, en-têtes, cookies, temps), historique, recherche, import et export.
- [x] Retiré de l'interface web : automatisations, scripts et tests, temps réel, gRPC, SOAP, LLM, MCP, tests de charge, capture, plugins, git, matrice d'environnements, inspection réseau, réglages avancés d'une requête.
- [x] Authentification : aucune, Basic, Bearer, clé d'API et OAuth 2. Les autres restent sur le bureau.
- [x] Les paramètres tiennent dans un petit panneau : mode clair, sombre ou système, langue, schéma de couleurs, accent, densité et taille du texte. Ni page de paramètres, ni éditeur de schémas.
- [x] Une seule entrée « Plus de fonctions dans l'application de bureau » donne la liste et le lien de téléchargement.
- [x] Rien n'est perdu : une collection qui contient des éléments avancés s'ouvre, ils sont marqués « bureau seulement » et leurs fichiers ne changent pas. Une requête qui a des scripts l'annonce et part sans les exécuter ; une authentification absente du web bloque l'envoi avec une explication.
- [x] Le web reprend l'apparence du bureau : styles, bordures, arrondis, espacement, sélecteurs, rail, onglets et zones redimensionnables. Mêmes composants de `packages/ui`, sans copie.
- [x] Le code des fonctions retirées n'est plus chargé par la page ; taille mesurée avant et après.
- [ ] La notice d'entrée, la comparaison du site et l'aide suivent cette liste, dans les trois langues.

## Décisions
- **Version web réduite** : elle vaut pour la page seule et pour la page avec un relais, qui ne sert plus qu'à joindre les API sans CORS. `ufetch serve` garde l'interface complète : son cœur tourne sur la machine de l'utilisateur.
- **Git sur le web** : absent, avec ou sans relais.
- **Choix à la compilation** : `uf_core::essential::ESSENTIAL` vaut vrai pour le cœur WASM. Les commandes retirées, QuickJS et le moteur git intégré (libgit2) n'y sont plus compilés ; ces deux moteurs, écrits pour le web seul, sont supprimés du dépôt.
- **GraphQL** : bureau seulement, comme les autres protocoles. Une requête GraphQL peut toujours partir du web comme une requête HTTP en JSON.
- **Restent sur le web** : comparaison de réponses, filtre JSONPath, recherche et remplacement, documentation, génération de code. **Bureau seulement**, en plus de la liste : pot de cookies, liste des jetons, secrets d'équipe, notes, diagnostic, clonage, assistant.
- **Contrôle avant l'envoi** : fait par le cœur (`essential::check`), dossiers parents compris ; l'interface ne fait que le montrer.
- **Écrans du bureau** : réunis dans `packages/ui/src/advanced.tsx` et chargés à l'ouverture, partout. Le service worker de la page ne les garde pas : `vite.config.ts` lit les `import()` de ce fichier.
- **Suppression d'une collection** : si elle contient `.git`, le web prévient toujours que des commits peuvent ne pas être poussés ; il ne sait pas le vérifier.
- **Un seul onglet** : une page qui attend le cœur démarre d'elle-même quand l'autre onglet se ferme.

## Mesures
De l'ouverture à la première requête envoyée (`node e2e/size.mjs` dans `apps/web`), octets bruts puis brotli :

| Fichiers   | Avant                  | Après                  |
| ---------- | ---------------------- | ---------------------- |
| Cœur WASM  | 18 784 222 / 5 760 971 | 10 072 481 / 3 266 552 |
| JavaScript | 5 211 728 / 1 498 382  | 4 614 950 / 1 353 105  |

Le JavaScript baisse peu : la page garde hors ligne l'éditeur, l'aperçu PDF et l'éditeur de descriptions, qui restent sur le web.
