# 58 : Visualizer (`pm.visualizer`)

> Rendu personnalisé d'une réponse par un gabarit, compatible avec `pm.visualizer.set(template, data)` de Postman.

**Phase :** P4 · **Dépend de :** [25](25-scripts-pm.md)

## Périmètre
- `pm.visualizer.set(template, data)` : gabarit Handlebars rendu dans un onglet « Visualisation » de la réponse.
- **Sécurité** : iframe sandboxée avec scripts autorisés mais **origine isolée et IPC inaccessible** ; communication limitée à `postMessage` filtré ; aucune ressource distante sauf autorisation explicite par collection (bibliothèques de graphiques embarquées proposées).

## Critères d'acceptation
- [ ] Les visualisations des collections publiques de Postman du corpus s'affichent.
- [ ] Un gabarit malveillant ne peut ni appeler l'IPC ni lire les données d'une autre réponse (test de sécurité).
