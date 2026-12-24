# 63 : Assistant IA local

**Phase** P5 · **Statut** fait · **Dépend de** 50, 52

## But
Assistant optionnel sur un LLM local (Ollama, llama.cpp) ou une API choisie. **Désactivé par défaut**, aucun appel sans configuration explicite. Toute modification proposée est un diff relu, jamais appliquée en silence.

## À construire
- Paramètres « Assistant » (plan 09) : `assistant.enabled` (false), fournisseur, URL, modèle, clé (variable secrète, plan 15).
- Boucle agent dans `uf-core` : appels LLM via le plan 50 (outils au format du fournisseur), outils = **ceux du serveur MCP** (plan 52) appelés en interne, avec les mêmes permissions et le même filtre de masquage des secrets.
- Tâches : générer des tests depuis des réponses réelles ; expliquer une erreur (statut, body, diff avec un envoi réussi, plan 39) ; description en langage naturel → requête ou automatisation validée en `dryRun`.
- Sorties en écriture présentées comme diff sémantique (plan 36), appliquées sur confirmation.
- UI : panneau latéral de conversation, chargé à la demande.

## Tests
- Réglages par défaut : aucune requête vers un LLM possible (le moteur refuse ; test hors ligne).
- Secrets : même test que le plan 52 (secrets connus injectés, toutes les données envoyées au modèle scannées).

## Critères d'acceptation
- [x] Avec les réglages par défaut, aucun appel LLM n'est possible (test hors ligne).
- [x] Aucun secret n'est envoyé au modèle (même test que le serveur MCP).

## Réalisé

- `uf-model::settings::AssistantSettings` (`assistant.*`) : désactivé par défaut (`enabled: false`), fournisseur (Ollama par défaut), URL, modèle, `keySecret` (nom de variable secrète ou gabarit `{{nom}}`) et nombre maximal de tours (`maxSteps`).
- `uf-core::assistant` : boucle agent (plafonnée), outils MCP via le trait `Host`, implémenté par `uf-mcp::Server` — mêmes permissions de collection, même masquage. Les outils d'écriture ne sont jamais appelés par la boucle : l'outil local `propose_change` produit un diff sémantique (`uf-store::semantic::diff`) et un patch ; `assistant_apply` n'écrit qu'après confirmation.
- `uf-core::assistant::complete` passe par le pipeline LLM du plan 50 (fournisseur, URL, auth, variables, flux, erreurs). Les secrets connus (variables secrètes et clé) sont masqués avant chaque envoi, dans les messages, arguments et définitions d'outils.
- UI : dialogue « Assistant IA » chargé à la demande (outil de la coque) : conversation, contexte joint, trois amorces (tests depuis une réponse réelle, explication d'une erreur avec diff, description → requête ou automatisation), propositions avec diff et boutons Appliquer/Ignorer. Réglages issus du schéma, traduits en/fr/es.
- Tauri : `assistant_status`, `assistant_send`, `assistant_apply` ; transports, bindings et schéma régénérés.
- Tests : `crates/uf-core/tests/assistant.rs` (réglages par défaut → aucun appel ; boucle avec outils, masquage et proposition non écrite ; dryRun ; appel HTTP réel à travers le pipeline LLM avec masquage), hôte MCP dans `crates/uf-mcp/tests/server.rs`, et Vitest `packages/ui/src/assistant/assistant.test.tsx`.

## Décisions et écarts

- Les outils d'écriture MCP ne sont pas offerts à la boucle : `propose_change` produit un brouillon validé par `uf-store::file::read` (et `automation::check` pour une automatisation) puis un diff ; l'application est un geste séparé. Les outils de lecture et d'exécution restent ceux du serveur MCP, filtrés par la politique de la collection.
- La clé d'API est un nom de variable secrète (ou un gabarit `{{…}}`) résolu dans la portée de la collection ; sa valeur et toutes les variables secrètes sont retirées de tout envoi au modèle.
- Le fil de conversation est renvoyé par l'UI dans le contexte du tour suivant : le cœur ne garde pas d'état entre deux tours.
- La génération de tests est une proposition de scripts post-response ajoutée à la requête ; l'utilisateur joint la réponse réelle dans le contexte.
