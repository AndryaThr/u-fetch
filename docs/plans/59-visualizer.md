# 59 : Visualizer (`pm.visualizer`)

**Phase** P4 · **Statut** fait (Windows et Linux) · **Dépend de** 26

## But
Rendu personnalisé d'une réponse par un gabarit Handlebars, compatible `pm.visualizer.set(template, data, options)` de Postman, dans une iframe isolée.

## À construire
- `pm.visualizer.set(template, data)` (plan 26) : le script renvoie `{ template, data }` dans `ScriptResult`.
- Rendu dans l'iframe (pas dans le cœur) : Handlebars (paquet `handlebars`, embarqué) exécuté **dans l'iframe**.
- Iframe : `sandbox="allow-scripts"` **sans** `allow-same-origin` (origine opaque), contenu par `srcdoc` ; aucun accès à `window.parent` utile ni à l'IPC Tauri.
- Communication : `postMessage` filtré (types autorisés : `pm.getData` → données de cette réponse seulement ; redimensionnement).
- Ressources distantes : bloquées par une CSP dans `srcdoc` (`default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:`), sauf autorisation explicite par collection (`ufetch.yaml > visualizer.allowedOrigins`).
- Bibliothèques de graphiques embarquées proposées : non faites (pas de Chart.js embarqué) ; un gabarit peut exécuter ses propres `<script>` en ligne.

## Critères d'acceptation
- [x] Les visualisations des collections publiques de Postman du corpus s'affichent. *(`packages/ui/src/request/visualizer.test.tsx` exécute le document dans jsdom : Handlebars rend le gabarit ; gabarit du corpus Postman compilé ; Windows et Linux ; l'app lancée reste à vérifier)*
- [x] Un gabarit malveillant ne peut ni appeler l'IPC ni lire les données d'une autre réponse (test de sécurité). *(`visualizer.test.tsx` : sandbox sans `allow-same-origin`, CSP `default-src 'none'`, échappement de `</script>`, filtre `event.source` + `pm.getData` de cette réponse seulement)*

## Réalisé
- `uf-script` : type `Visualizer { template, data, allowedOrigins }`, champ `ScriptResult.visualizer`, `pm.visualizer.set/clear` (JS), `ScriptReport.visualizer`.
- `uf-core` : `complete()` pose `allowedOrigins` depuis `ufetch.yaml > visualizer.allowedOrigins` ; `ScriptReport` le transmet à l'UI.
- UI : onglet « Visualisation » dans `ResponsePane`, `VisualizerView.tsx` (iframe `sandbox=allow-scripts`, `srcdoc` avec CSP stricte, Handlebars embarqué par `handlebars/…min.js?raw`, postMessage filtré par `event.source`, redimensionnement).
- Modèle : `visualizer.allowedOrigins` dans le manifeste.
- Reste : pas de bibliothèques de graphiques préembarquées (Chart.js…).

## Révision du plan 65

- Le visualiseur ne s'affichait dans aucune vraie page : un `srcdoc` hérite de la politique de l'application, qui bloque les scripts en ligne, et jsdom ne l'applique pas. Le document va maintenant dans `frame.html`, servie par chaque hôte avec `Content-Security-Policy: sandbox allow-scripts` : `uf://…/frame` sur le bureau, l'agent, et le service worker sur le web. Vérifié dans Chrome par l'agent et sur le web (`apps/web/e2e/shared.test.mjs`).
- `unsafe-eval` y est permis : Handlebars compile ses gabarits ainsi. L'origine opaque et la politique du document restent la barrière.
