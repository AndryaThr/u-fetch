# 63 : Assistant IA local

**Phase** P5 · **Statut** à faire · **Dépend de** 50, 52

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
- [ ] Avec les réglages par défaut, aucun appel LLM n'est possible (test hors ligne).
- [ ] Aucun secret n'est envoyé au modèle (même test que le serveur MCP).
