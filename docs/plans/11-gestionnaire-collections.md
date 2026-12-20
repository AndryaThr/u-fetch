# 11 : Gestionnaire de collections

> L'écran d'accueil : toutes les collections connues, avec favoris, récents, étiquettes et aperçu git. **Une collection = un dossier = un projet git.**

**Phase :** P1 · **Dépend de :** [03](03-format-fichiers.md), [07](07-identite-visuelle.md) · **Lié à :** [21 Git de base](21-git-base.md) (aperçu git), [22 Import](22-import-export-socle.md)

## 1. Un projet git par collection
- **Chaque collection est son propre dépôt git** : historique, branches, remotes et droits d'accès propres sur la forge. Créer une collection fait un `git init` ; une collection peut aussi être **clonée depuis une URL** (HTTPS ou SSH).
- Le gestionnaire git (plans 21 et 38) opère sur le dépôt de la collection active.
- Cas avancé : collection dans le **sous-dossier d'un dépôt existant** (monorepo applicatif), signalée comme telle ; les opérations git se font sur le dépôt parent, filtrées sur le dossier.

## 2. L'écran Collections
Accueil de l'app, et panneau latéral repliable.

| Fonction | Détail |
|---|---|
| Liste | Nom, chemin, **aperçu git** (branche, avance/retard, modifications, dernier commit, mini graphe : fourni par le plan 21), nombre de requêtes, dernière ouverture |
| **Favoris** | Étoile sur une collection : épinglée en tête, triable par glisser-déposer, `Ctrl+1…9`, palette de commandes |
| **Requêtes favorites** | Étoile sur une requête ou une automatisation : section « Favoris » **toutes collections confondues** ; un clic l'ouvre dans sa collection |
| Récents | Dernières collections et requêtes ouvertes |
| Organisation | Étiquettes et groupes libres, couleur par collection, recherche floue sur nom, étiquette et chemin |
| Création | Nouvelle collection (dossier + `git init` + `.gitignore`), **clone** depuis une URL, **import** en nouvelle collection et nouveau dépôt (plan 22), ajout d'un dossier existant |
| Ouverture | Une collection par fenêtre ou plusieurs dans la même fenêtre (onglets de collection), chacune avec ses environnements |
| Retrait | « Retirer de la liste » (fichiers intacts) ou « Supprimer du disque » (double confirmation, avertissement si des commits ne sont pas poussés) ; archivage |
| Santé | Collection introuvable (dossier déplacé, disque absent) signalée, avec « relocaliser » |

La recherche **dans toutes les collections** (nom, URL, contenu) est livrée par le plan [12](12-arbre-collection.md).

## 3. Stockage
- Liste, favoris, étiquettes, couleurs et récents sont des **données locales de l'utilisateur** : base globale dans `%LOCALAPPDATA%\u-fetch\` ou `~/.local/share/u-fetch/`. **Jamais écrites dans le dépôt d'une collection.**
- Export et import de la liste (YAML : chemins, URL des remotes, favoris, étiquettes) ; sur une autre machine, le gestionnaire **reclone** les collections depuis leurs URL.
- Les **variables globales** (portée « globales » de Postman) sont aussi locales à l'utilisateur, communes à toutes les collections.
- Paramètres : `collections.defaultFolder` (défaut `~/u-fetch/collections`), `collections.openIn`.

## Critères d'acceptation
- [ ] Créer, cloner (HTTPS et SSH), ajouter et retirer une collection depuis l'écran.
- [ ] Favoris de collections et de requêtes persistants, triables, accessibles au clavier.
- [ ] Aucune donnée du gestionnaire n'apparaît dans `git status` d'une collection.
- [ ] Export de la liste puis import sur une machine vierge : les collections sont reclonées.
