# 39 : Mode watch

> Rejouer une requête ou un dossier, tests compris, dès qu'un fichier change ou à intervalle fixe. Utile pendant le développement d'une API.

**Phase :** P2 · **Dépend de :** [26](26-tests-assertions.md), [29](29-runner.md)

## Périmètre
- Déclencheurs : modification d'un fichier de la collection, d'un **dossier externe surveillé** (le code source de l'API en développement), ou intervalle fixe.
- Cible : une requête, un dossier ou une automatisation.
- Panneau dédié : dernier résultat, évolution des tests, notification discrète en cas de régression.
- CLI : `ufetch run <cible> --watch [--watch-path ./src] [--interval 10s]`.
- Debounce pour ne pas lancer une exécution par fichier lors d'un build.

## Critères d'acceptation
- [ ] Une modification d'un fichier surveillé relance la cible une seule fois (debounce).
- [ ] Arrêt propre du mode watch, sans exécution orpheline.
