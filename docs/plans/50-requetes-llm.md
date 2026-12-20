# 50 : Requêtes LLM

> Un type de requête dédié aux API de modèles de langage : compatible OpenAI, Anthropic et Ollama, réponse en streaming, comptage des tokens, rendu Markdown. Entièrement hors ligne avec un modèle local.

**Phase :** P3 · **Dépend de :** [43](43-sse.md)

## Périmètre
- Fournisseurs : API compatibles OpenAI, Anthropic, Ollama (local), et toute URL compatible.
- Éditeur : modèle, messages (système, utilisateur, assistant), paramètres (température, max tokens…), outils (JSON Schema).
- Réponse **en streaming** (SSE, plan 43), assemblée et rendue en Markdown ; vue brute des événements disponible.
- **Comptage des tokens** (entrée, sortie) et durée ; coût estimé si l'utilisateur renseigne un tarif.
- Clé d'API en variable secrète (plan 15).
- Aucun fournisseur appelé sans configuration explicite.

## Backend de test
LLM factice compatible OpenAI et Anthropic (streaming, comptage de tokens déterministe) ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Une conversation en streaming contre le LLM factice s'affiche au fil de l'eau, avec les bons comptes de tokens.
- [ ] Fonctionne avec Ollama sans aucune connexion Internet.
