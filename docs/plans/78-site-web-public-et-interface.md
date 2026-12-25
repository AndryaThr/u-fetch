# 78 : Site public, version web ouverte à tous et retouches de l'interface

**Phase** P9 · **Statut** en cours · **Dépend de** 10, 25, 66, 77 · Modèle pour les builds et le déploiement : turbodl.

## But
Rendre u-fetch accessible à tout le monde : une page d'accueil publique, une version web utilisable sans installation, une aide complète. Corriger en même temps ce qui gêne dans l'interface, et rendre le thème cohérent.

Domaine prévu : `https://u-fetch.herilanto.com`. Le déploiement se fera plus tard ; ce plan prépare tout ce qu'il faut (plans 70, 71, 73).

## Lot A : retouches rapides de l'interface (web et app)
- [x] Clic droit sur un onglet : fermer, fermer les autres, à gauche, à droite, tout fermer, épingler.
- [x] Le rail se déplie pour afficher le libellé de chaque icône.
- [x] Méthodes de l'arbre dans une pastille compacte.
- [x] Cases de la vue collection : méthode et nom alignés au centre.
- [x] Vue collection : aucun libellé de bouton terminé par des points de suspension.
- [x] Icônes distinctes pour la matrice d'environnements et l'orientation requête / réponse.
- [x] Le serveur de mock n'est plus proposé dans l'application.
- [x] Lien vers l'aide dans l'application de bureau.
- [x] Chaque zone de l'interface est redimensionnable, et sa taille est conservée.

## Lot B : git dans une collection (app)
- [x] Barre en bas : dépôt, branche, fichiers indexés / modifiés / en conflit ou « à jour », commits à tirer et à pousser, dernier fetch. Un clic ouvre git.

## Lot C : thème et paramètres (web et app)
- [x] Un seul sélecteur de schéma ; chaque schéma a une version claire et une version sombre ; le mode (système, clair, sombre) reste à part.
- [x] Le sélecteur montre les couleurs de chaque schéma.
- [x] D'autres schémas.
- [x] L'éditeur de schéma s'ouvre dans une fenêtre à part, avec un aperçu toujours visible.
- [x] Un sélecteur de couleur propre à l'application, utilisé partout, accent compris, avec aperçu.
- [x] Styles de design au choix (à plat, cartes, et d'autres styles simples).
- [x] Bordures de l'interface activables ; les thèmes s'adaptent au style et aux bordures.
- [x] Paramètres rangés par catégorie, une page par catégorie.
- [x] Aperçu pour les réglages visuels (polices, apparence).
- [x] Les fichiers de paramètres et de thèmes existants restent lus.

## Lot D : version web ouverte à tous
- [x] Git, plugins et ce qu'un navigateur ne sait pas faire restent affichés ; les ouvrir explique la fonction, dit qu'elle n'existe pas sur le web et donne le lien de téléchargement.
- [x] Une notice liste tout ce qui manque sur le web, avec le lien de téléchargement.
- [x] Avant la première entrée : stockage local, informations importantes, liens vers les conditions et la confidentialité.

## Lot E : site (`apps/docs`)
- [ ] Page d'accueil avec accès à l'application web, à l'aide, aux téléchargements et aux documents légaux.
- [ ] FAQ, aide complète en markdown, dont la création de plugins.
- [ ] Conditions d'utilisation, confidentialité, licences tierces.
- [ ] Page de téléchargement alimentée par `downloads/versions.json`.
- [ ] L'application web est construite dans `/app/` du même site.

## Lot F : serveur de test et données de démonstration
- [x] Le serveur de test couvre tout ce que l'application sait faire.
- [x] Des collections de démonstration appellent chacun de ses endpoints ; elles sont livrées dans `dist` et présentes sur le web en développement.

## Lot G : builds et déploiement (préparés, non lancés)
- [ ] Workflows et actions sur le modèle de turbodl : `package`, `deploy-docs`, `release`, `nightly`, `vps-ssh`, `publish-downloads`, `versions.json`.

## Décisions
- **Schéma** : un schéma `x` est la paire de fichiers `x-light` et `x-dark`. Le format des fichiers ne change pas ; un thème personnel sans suffixe reste utilisable.
- **Serveur de mock** : retiré de l'interface seulement. `ufetch mock` et le cœur le gardent.
- **Composants** : ceux de shadcn quand ils existent (Radix), repris dans `packages/ui/src/ui`.
- **Notice d'entrée du web** : acceptée une fois par navigateur ; rien n'est écrit avant. Le bandeau permanent disparaît : il ne revient que pour un refus CORS ou un stockage presque plein.
- **Git sur le web** : absent de la page seule ; un relais d'équipe, qui joint les dépôts, le rend.
- **Adresses relatives** : la même construction du web vit à la racine d'un agent et sous `/app/` du site.
- **Rechargement du web** : les fichiers encore tenus par la page qui se ferme sont attendus ; avant, la liste des collections pouvait paraître vide.
- **Serveur de test** : `yarn demo` l'ouvre sur des ports fixes (4010 à 4020). Il accepte alors les pages web de cette machine seulement ; ailleurs, CORS reste fermé.
- **Démonstration** : sept collections dans `examples/demo`. Un test échoue si une route du serveur n'y est pas appelée ; un autre joue chaque requête et chaque automatisation avec `ufetch run`. gRPC, MQTT et MCP y passent par des automatisations.
- **Démonstration dans `dist`** : `cargo xtask demo`, appelé à la fin de `cargo xtask package`, les copie dans `portable/data/demo` si elles n'y sont pas. Les archives et les installeurs ne les contiennent pas.

## État au 26/12/2026
En pause, à la demande : lots A, B, C, D et F terminés ; lots E (site) et G (déploiement) à faire. Restent aussi les vérifications finales (tests complets, tests de bout en bout du bureau) et la reconstruction de `dist`, dont l'application date d'avant ce plan. Rien n'a été vérifié sous Linux.
