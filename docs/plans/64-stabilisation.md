# 64 : Stabilisation 1.0

> Audits, documentation complète et gel du format avant la 1.0.

**Phase :** P6 · **Dépend de :** tous les plans P1 à P5

## Périmètre
- **Accessibilité** : audit manuel (clavier, lecteurs d'écran NVDA et Orca, contrastes) en plus des contrôles `axe-core`.
- **Sécurité** : audit de la sandbox des scripts, de la preview HTML, du visualizer, du proxy, des plugins et du protocole `uf://` ; campagne de fuzzing prolongée de tous les parsers.
- **Compatibilité** : `pm-compat` à 99 % ; corpus d'import complété.
- **Documentation** complète en en, fr, es ; guides de migration « depuis Postman / Insomnia / Bruno / SoapUI ».
- **Gel du format v1** : engagement de compatibilité ascendante, spécification publiée.
- Tri des bugs ouverts ; budgets de performance revérifiés sur toutes les mesures.

## Critères d'acceptation
- [ ] Aucun problème bloquant ouvert à l'issue des audits.
- [ ] Tous les budgets de performance respectés sur Windows et Linux.
- [ ] Spécification du format v1 ajoutée au site de documentation.
