# 83 : Version web réduite à l'essentiel

**Phase** P9 · **Statut** à faire · **Dépend de** 66, 67, 78, 84 · Issu du plan 78

## But
Une version web simple : envoyer une requête, gérer ses variables et son authentification. Le reste est dans l'application de bureau.

## À faire
Remplace le premier point du lot D du plan 78 : le web ne montre plus les fonctions avancées pour les expliquer, il ne les montre plus.

- [ ] Gardé : collections et dossiers, requêtes HTTP (méthode, URL, paramètres, en-têtes, body), authentification, variables et environnements, réponse (corps, en-têtes, cookies, temps), historique, recherche, import et export.
- [ ] Retiré de l'interface web : automatisations, scripts et tests, temps réel, gRPC, SOAP, LLM, MCP, tests de charge, capture, plugins, git, matrice d'environnements, inspection réseau, réglages avancés d'une requête.
- [ ] Authentification : aucune, Basic, Bearer, clé d'API et OAuth 2. Les autres restent sur le bureau.
- [ ] Les paramètres tiennent dans un petit panneau : mode clair, sombre ou système, langue, schéma de couleurs, accent, densité et taille du texte. Ni page de paramètres, ni éditeur de schémas.
- [ ] Une seule entrée « Plus de fonctions dans l'application de bureau » donne la liste et le lien de téléchargement.
- [ ] Rien n'est perdu : une collection qui contient des éléments avancés s'ouvre, ils sont marqués « bureau seulement » et leurs fichiers ne changent pas. Une requête qui a des scripts l'annonce et part sans les exécuter ; une authentification absente du web bloque l'envoi avec une explication.
- [ ] Le web reprend l'apparence du bureau : styles, bordures, arrondis, espacement, sélecteurs, rail, onglets et zones redimensionnables. Mêmes composants de `packages/ui`, sans copie.
- [ ] Le code des fonctions retirées n'est plus chargé par la page ; taille mesurée avant et après.
- [ ] La notice d'entrée, la comparaison du site et l'aide suivent cette liste, dans les trois langues.

## Décisions
- **Version web réduite** : elle vaut pour la page seule et pour la page avec un relais, qui ne sert plus qu'à joindre les API sans CORS. `ufetch serve` garde l'interface complète : son cœur tourne sur la machine de l'utilisateur.
- **Git sur le web** : absent, avec ou sans relais.
