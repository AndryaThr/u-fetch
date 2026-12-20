# 17 : Historique et rejeu

> Chaque envoi est enregistré tel qu'il a été émis (après résolution), avec sa réponse. On le retrouve, on le rejoue, on compare deux envois.

**Phase :** P1 · **Dépend de :** [12](12-editeur-requete-http.md), [16](16-visualiseur-reponse.md)

## Périmètre
- Stockage SQLite local (`.ufetch/local.db`), écrit de façon asynchrone ; body compressé en zstd, plafond configurable (paramètres « Historique et données », plan 08).
- Liste virtualisée, **recherche plein texte** (FTS5) et filtres : statut, méthode, hôte, date, collection.
- **Rejeu** à l'identique (requête résolue enregistrée) ou avec l'environnement courant (requête source réévaluée).
- Comparaison de deux envois (diff texte en P1 ; diff sémantique avec le plan 38).
- « Enregistrer dans la collection » depuis une entrée d'historique.
- Valeurs secrètes masquées par défaut (plan 14).
- L'historique ne contient aucune donnée de collection : on peut le supprimer sans rien perdre d'autre.

## Critères d'acceptation
- [ ] 100 000 entrées : recherche < 100 ms, liste fluide.
- [ ] Le rejeu à l'identique émet exactement la même requête (vérifié par le journal du backend de test).
- [ ] Aucune valeur secrète en clair dans la base avec les réglages par défaut.
