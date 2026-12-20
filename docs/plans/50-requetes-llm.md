# 50 : Requêtes LLM

**Phase** P3 · **Statut** à faire · **Dépend de** 43

## But
Type de requête pour les API de LLM (compatible OpenAI, Anthropic, Ollama, toute URL compatible) : streaming, comptage des tokens, rendu Markdown. Hors ligne avec un modèle local. Aucun fournisseur appelé sans configuration explicite.

## Format `*.llm.yaml`
```yaml
format: 1
id: 01JFT0LLM0000000000000000A
name: Résumé
provider: openai                  # openai | anthropic | ollama | compatible
url: "{{llmUrl}}"                 # défaut selon le fournisseur, jamais appelé sans action
auth: { type: bearer, token: "{{llmKey}}" }   # anthropic : header x-api-key
model: "{{llmModel}}"
params: { temperature: 0.2, maxTokens: 1024, stream: true }
system: |
  Tu résumes en trois phrases.
messages:
  - { role: user, content: "{{texte}}" }
tools: []                         # { name, description, inputSchema (JSON Schema) }
pricing: { inputPerMTok: 0, outputPerMTok: 0 }   # facultatif, pour le coût estimé
```
Ajouter l'extension `.llm.yaml` à la liste du plan 03. `record!` `LlmRequest`, `Kind::Llm`, corpus, schéma.

## À construire
- `crates/uf-exec/src/llm.rs` : construction du body par fournisseur (OpenAI Chat Completions / Responses, Anthropic Messages, Ollama `/api/chat`), envoi par le moteur HTTP ; streaming via le parser SSE du plan 43 (Ollama : JSON lignes).
- Assemblage du texte (deltas), appels d'outils affichés, `usage` lu dans la réponse (tokens entrée/sortie) ; à défaut, estimation signalée comme telle. Durée, coût estimé si `pricing` renseigné.
- UI : éditeur (modèle, messages système/utilisateur/assistant, paramètres, outils), réponse rendue en Markdown (rendu sûr : pas de HTML brut, pas d'images distantes chargées automatiquement), vue brute des événements.
- Clé d'API en variable secrète (plan 15).

## Backend de test (`tests/server/src/routes/llm.js`)
LLM factice : `POST /llm/openai/v1/chat/completions` et `POST /llm/anthropic/v1/messages`, streaming SSE au format de chaque fournisseur, texte et comptes de tokens déterministes (ex. 1 token par mot), appel d'outil simulé. Tests `node:test`.

## Tests
- Streaming contre le LLM factice : texte assemblé et comptes de tokens exacts.
- Ollama : test manuel documenté (ou test ignoré par défaut si `OLLAMA_URL` absent), sans Internet.

## Critères d'acceptation
- [ ] Une conversation en streaming contre le LLM factice s'affiche au fil de l'eau, avec les bons comptes de tokens.
- [ ] Fonctionne avec Ollama sans aucune connexion Internet.
