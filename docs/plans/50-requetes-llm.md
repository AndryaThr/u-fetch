# 50 : Requêtes LLM

**Phase** P3 · **Statut** fait (Windows ; Linux et Ollama réel à vérifier) · **Dépend de** 43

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
- [x] Une conversation en streaming contre le LLM factice s'affiche au fil de l'eau, avec les bons comptes de tokens. *(formats OpenAI, Anthropic et Ollama : `crates/uf-core/tests/llm.rs` ; affichage : `packages/ui/src/llm/llm.test.tsx`)*
- [ ] Fonctionne avec Ollama sans aucune connexion Internet. *(vérifié seulement contre le faux serveur au format Ollama : Ollama n'est pas installé sur la machine de développement)*

## Test manuel avec Ollama
```sh
ollama pull llama3.2
OLLAMA_URL=http://localhost:11434 OLLAMA_MODEL=llama3.2 cargo test -p uf-core --test llm -- --ignored
```

## Réalisé
- `crates/uf-core/src/llm.rs` : adresse complétée, en-têtes et body de chaque fournisseur : OpenAI Chat Completions, ou Responses si l'URL finit par `/responses`, Anthropic Messages, Ollama `/api/chat`, équivalents d'OpenAI. Les variables sont rendues dans les chaînes du JSON : un guillemet ou un retour à la ligne ne casse rien.
- `crates/uf-exec/src/llm.rs` : lecture des réponses, en flux (SSE ou une ligne JSON par morceau) ou non : texte, raisonnement, appels d'outils, raison d'arrêt, erreur, tokens et coût. Le résultat accompagne la réponse (`ResponseMeta.llm`), donc aussi dans l'historique.
- UI : `packages/ui/src/llm/`, éditeur de conversation, réponse au fil de l'eau, bouton « Poursuivre la conversation ». Les événements bruts restent dans l'onglet « Événements ».
- Markdown par `react-markdown` et `remark-gfm` : HTML brut montré comme du texte, images jamais chargées, liens `http(s)` ouverts dans le navigateur.
- LLM factice : `tests/server/src/routes/llm.js`.

## Décisions et écarts
- La construction du body est dans `uf-core`, avec celles de GraphQL et de SOAP, et non dans `uf-exec`.
- Le format d'une réponse est reconnu à sa forme, pas au fournisseur choisi.
- Anthropic : un jeton `bearer` sans préfixe part dans `x-api-key`. `anthropic-version` vaut `2026-10-21`, ou `2023-06-01` quand la requête règle `temperature`, `top_p` ou `top_k`, que la nouvelle version refuse. Un en-tête écrit dans le fichier l'emporte. `max_tokens`, obligatoire, vaut 16 000 par défaut.
- Les autres clés de `params` partent telles quelles dans le body (`seed`, `output_config`, `stream_options`…).
- `stream_options.include_usage` n'est envoyé qu'à OpenAI : des équivalents le refusent. Sans compte du serveur, l'estimation est de quatre caractères par token, et signalée.
- Les tokens lus ou écrits dans le cache d'Anthropic sont comptés au prix normal : le coût est alors surestimé.
- Délai de réponse : 10 minutes au lieu de 30 secondes, tant qu'aucune couche de réglages n'en choisit un.
- `messages[].toolCalls` et `messages[].toolCallId` ajoutés au format, pour rendre à la main le résultat d'un outil.
- Pas de scripts ni d'assertions propres à une requête LLM ; ceux des dossiers s'appliquent.
- UI vérifiée dans jsdom, pas encore dans l'application lancée. Aucun fournisseur réel n'a été appelé.
