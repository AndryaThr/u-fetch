# 62 : Assistant IA local

> Un assistant optionnel, branché sur un LLM local (Ollama, llama.cpp) ou sur une API choisie par l'utilisateur. **Désactivé par défaut** ; aucun appel sans configuration explicite.

**Phase :** P5 · **Dépend de :** [49](49-requetes-llm.md), [51](51-serveur-mcp.md)

## Périmètre
- Générer des tests pour une requête à partir de réponses réelles.
- Expliquer une erreur (statut, body, diff avec un envoi réussi).
- Convertir une description en langage naturel en requête ou en automatisation (validée en `dryRun`).
- Réutilise les outils du serveur MCP (plan 51) : mêmes permissions, même masquage des secrets.
- Toute modification proposée est un diff relu par l'utilisateur, jamais appliquée en silence.

## Critères d'acceptation
- [ ] Avec les réglages par défaut, aucun appel LLM n'est possible (test hors ligne).
- [ ] Aucun secret n'est envoyé au modèle (même test que le serveur MCP).
