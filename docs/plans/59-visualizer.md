# 59 : Visualizer (`pm.visualizer`)

**Phase** P4 · **Statut** à faire · **Dépend de** 26

## But
Rendu personnalisé d'une réponse par un gabarit Handlebars, compatible `pm.visualizer.set(template, data, options)` de Postman, dans une iframe isolée.

## À construire
- `pm.visualizer.set(template, data)` (plan 26) : le script renvoie `{ template, data }` dans `ScriptResult`.
- Rendu dans l'iframe (pas dans le cœur) : Handlebars (paquet `handlebars`, embarqué) exécuté **dans l'iframe**.
- Iframe : `sandbox="allow-scripts"` **sans** `allow-same-origin` (origine opaque), contenu par `srcdoc` ; aucun accès à `window.parent` utile ni à l'IPC Tauri (vérifier que l'API Tauri n'est pas injectée dans les iframes : `withGlobalTauri` désactivé, capabilities limitées à la fenêtre principale).
- Communication : `postMessage` filtré (types autorisés : `pm.getData` → données de cette réponse seulement ; redimensionnement).
- Ressources distantes : bloquées par une CSP dans `srcdoc` (`default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:`), sauf autorisation explicite par collection (`ufetch.yaml > visualizer.allowedOrigins`). Bibliothèques de graphiques embarquées proposées (ex. Chart.js) injectables sans réseau.

## Tests
- Visualisations des collections publiques Postman du corpus : rendu sans erreur.
- Sécurité : gabarit qui tente `window.parent.__TAURI__`, `fetch('ipc://…')`, lecture d'une autre réponse, chargement d'une image distante → tous échouent (test E2E/Vitest avec jsdom limité ; E2E dans la webview pour la preuve finale).

## Critères d'acceptation
- [ ] Les visualisations des collections publiques de Postman du corpus s'affichent.
- [ ] Un gabarit malveillant ne peut ni appeler l'IPC ni lire les données d'une autre réponse (test de sécurité).
