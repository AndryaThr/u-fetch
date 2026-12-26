# Référence : périmètre

Chaque fonction de Postman a son plan (voir la liste de l'[index](00-index.md#plans)) ; viser au minimum la parité de comportement, les fonctions cloud étant remplacées par un équivalent local.

## Hors périmètre (ne pas implémenter)

| Exclu | Raison / alternative |
|---|---|
| Synchronisation cloud propriétaire, comptes | contraire au local d'abord ; git le remplace |
| API Network public de Postman | collections publiques importées depuis un fichier ou une URL |
| Monitors hébergés | planificateur local et CI (plan 57) |
| Télémétrie et analytics | aucune, même anonyme ; un feedback ne part que si l'utilisateur l'écrit et clique sur « Envoyer » (plan 80) |
| macOS | cibles Windows et Linux ; le code reste portable |
| Relais public pour la version web | agent local ou relais auto-hébergé par l'équipe (plan 67) |

## Pistes après la version web (non engagées, ne pas anticiper)
macOS ; interface terminal (TUI) sur `uf-core` ; extension VS Code ; partage pair à pair chiffré.
