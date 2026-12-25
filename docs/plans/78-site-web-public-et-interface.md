# 78 : Site public, version web ouverte à tous et retouches de l'interface

**Phase** P9 · **Statut** en cours · **Dépend de** 10, 25, 66, 77 · Modèle pour les builds et le déploiement : turbodl.

## But
Rendre u-fetch accessible à tout le monde : une page d'accueil publique, une version web utilisable sans installation, une aide complète. Corriger en même temps ce qui gêne dans l'interface, et rendre le thème cohérent.

Domaine prévu : `https://u-fetch.herilanto.com`. Le déploiement se fera plus tard ; ce plan prépare tout ce qu'il faut (plans 70, 71, 73).

## Lot A : retouches rapides de l'interface (web et app)
- [ ] Clic droit sur un onglet : fermer, fermer les autres, à gauche, à droite, tout fermer, épingler.
- [ ] Le rail se déplie pour afficher le libellé de chaque icône.
- [ ] Méthodes de l'arbre dans une pastille compacte.
- [ ] Cases de la vue collection : méthode et nom alignés au centre.
- [ ] Vue collection : aucun libellé de bouton terminé par des points de suspension.
- [ ] Icônes distinctes pour la matrice d'environnements et l'orientation requête / réponse.
- [ ] Le serveur de mock n'est plus proposé dans l'application.
- [ ] Lien vers l'aide dans l'application de bureau.
- [ ] Chaque zone de l'interface est redimensionnable, et sa taille est conservée.

## Lot B : git dans une collection (app)
- [ ] Barre en bas : dépôt, branche, fichiers indexés / modifiés / en conflit ou « à jour », commits à tirer et à pousser, dernier fetch. Un clic ouvre git.

## Lot C : thème et paramètres (web et app)
- [ ] Un seul sélecteur de schéma ; chaque schéma a une version claire et une version sombre ; le mode (système, clair, sombre) reste à part.
- [ ] Le sélecteur montre les couleurs de chaque schéma.
- [ ] D'autres schémas.
- [ ] L'éditeur de schéma s'ouvre dans une fenêtre à part, avec un aperçu toujours visible.
- [ ] Un sélecteur de couleur propre à l'application, utilisé partout, accent compris, avec aperçu.
- [ ] Styles de design au choix (à plat, cartes, et d'autres styles simples).
- [ ] Bordures de l'interface activables ; les thèmes s'adaptent au style et aux bordures.
- [ ] Paramètres rangés par catégorie, une page par catégorie.
- [ ] Aperçu pour les réglages visuels (polices, apparence).
- [ ] Les fichiers de paramètres et de thèmes existants restent lus.

## Lot D : version web ouverte à tous
- [ ] Git, plugins et ce qu'un navigateur ne sait pas faire restent affichés ; les ouvrir explique la fonction, dit qu'elle n'existe pas sur le web et donne le lien de téléchargement.
- [ ] Une notice liste tout ce qui manque sur le web, avec le lien de téléchargement.
- [ ] Avant la première entrée : stockage local, informations importantes, liens vers les conditions et la confidentialité.

## Lot E : site (`apps/docs`)
- [ ] Page d'accueil avec accès à l'application web, à l'aide, aux téléchargements et aux documents légaux.
- [ ] FAQ, aide complète en markdown, dont la création de plugins.
- [ ] Conditions d'utilisation, confidentialité, licences tierces.
- [ ] Page de téléchargement alimentée par `downloads/versions.json`.
- [ ] L'application web est construite dans `/app/` du même site.

## Lot F : serveur de test et données de démonstration
- [ ] Le serveur de test couvre tout ce que l'application sait faire.
- [ ] Des collections de démonstration appellent chacun de ses endpoints ; elles sont livrées dans `dist` et présentes sur le web en développement.

## Lot G : builds et déploiement (préparés, non lancés)
- [ ] Workflows et actions sur le modèle de turbodl : `package`, `deploy-docs`, `release`, `nightly`, `vps-ssh`, `publish-downloads`, `versions.json`.

## Décisions
- **Schéma** : un schéma `x` est la paire de fichiers `x-light` et `x-dark`. Le format des fichiers ne change pas ; un thème personnel sans suffixe reste utilisable.
- **Serveur de mock** : retiré de l'interface seulement. `ufetch mock` et le cœur le gardent.
- **Composants** : ceux de shadcn quand ils existent (Radix), repris dans `packages/ui/src/ui`.
