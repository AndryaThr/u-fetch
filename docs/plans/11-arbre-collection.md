# 11 : Arbre de la collection et recherche

> L'arbre des requêtes d'une collection, synchronisé avec le disque, et la recherche globale. Le remplacement dans toute la collection arrive en P2.

**Phase :** P1 + lot P2 (remplacement) · **Dépend de :** [03](03-format-fichiers.md), [10](10-gestionnaire-collections.md)

## Périmètre
### Arbre
- Dossiers et éléments de tous types (icône par type, couleur de méthode).
- Créer, renommer (`git mv` + champ `name`), dupliquer, supprimer, **déplacer par glisser-déposer** (seule la clé `order` du fichier déplacé change).
- Liste **virtualisée** (TanStack Virtual) : 10 000+ éléments sans ralentissement.
- Badges d'état git par élément (fournis par le plan 20).

### Chargement et synchronisation
- Parsing parallèle (rayon) ; index en mémoire compact (ids, noms, méthode, URL) ; bodies et scripts chargés à la demande.
- **Cache d'index** SQLite (chemin, mtime, taille, hash) : seuls les fichiers modifiés sont relus ; l'arbre du cache s'affiche avant la fin de la vérification.
- **Watcher** (`notify`, debounce 50 ms) : ne réindexe que les fichiers touchés ; un `git checkout` de 2 000 fichiers = une seule réconciliation. Élément ouvert et modifié des deux côtés : bandeau « recharger / garder la mienne / comparer ».

### Recherche globale
- Dans la collection courante ou **dans toutes les collections** du gestionnaire : noms, URL, headers, bodies, scripts. Résultats avec la collection d'origine.
- Recherche floue (`nucleo`) sur les noms, plein texte sur le contenu.

### Lot P2 : rechercher et remplacer
- Remplacement dans toute la collection (texte ou regex), avec aperçu des changements par fichier et annulation.

## Critères d'acceptation
- [ ] Ouverture d'une collection de 10 000 requêtes en < 1 s à froid, < 300 ms à chaud avec cache (banc, plan 05).
- [ ] Une modification externe d'un fichier se reflète dans l'arbre en < 200 ms.
- [ ] Déplacer un élément ne modifie qu'un fichier sur disque.
- [ ] Lot P2 : remplacement avec aperçu, sans toucher aux fichiers non concernés.
