# 81 : Refonte totale du site

**Phase** P9 · **Statut** fait · **Dépend de** 25, 77, 78, 83 · Issu du plan 78

## But
Refaire le site (`apps/docs`) : une page d'accueil attirante, une documentation agréable à lire et des téléchargements clairs, en trois langues, en clair et en sombre.

Le site actuel est jugé laid : il est refait de zéro. Seuls restent le contenu markdown, les adresses des pages et la vérification des liens.

## Socle
- [x] `apps/docs` passe à React, Tailwind et aux composants shadcn de `packages/ui`, avec les mêmes couleurs que l'application.
- [x] Chaque page est écrite en HTML à la construction : elle se lit sans JavaScript et reste indexable. React n'anime ensuite que le menu, les sélecteurs, la recherche et la galerie.
- [x] Les adresses actuelles ne changent pas ; `verify.mjs` contrôle toujours les liens internes dans les trois langues.

## En-tête et pied de page
- [x] En-tête : icône et nom de l'application, documentation, téléchargements, FAQ, recherche, et un bouton bien visible « Ouvrir l'application web ».
- [x] Thème clair, sombre ou système : choix gardé d'une visite à l'autre, sans éclair de la mauvaise couleur au chargement.
- [x] Langue choisie dans une liste déroulante (anglais, français, espagnol), qui ouvre la même page dans l'autre langue.
- [x] Sur un petit écran, la navigation tient dans un menu.
- [x] Pied de page : documentation, téléchargements, code source, conditions, confidentialité, licences.

## Page d'accueil
- [x] Première vue : ce que fait u-fetch en une phrase, une grande capture de l'application, « Télécharger » et « Ouvrir l'application web ».
- [x] Captures réelles : requête et réponse, collections et git, temps réel, automatisations, tests de charge, thèmes. Chacune existe en clair et en sombre, et suit le thème du site.
- [x] Un script prend les captures avec les collections d'`examples/demo`, dans un navigateur sans fenêtre : elles se refont en une commande et ne montrent aucune donnée personnelle.
- [x] Images d'ambiance créées pour le site (fond de la première vue, illustrations des sections), en SVG quand c'est possible, en clair et en sombre.
- [x] Sections : fonctions principales, protocoles pris en charge, données gardées sur la machine, comparaison du bureau et du web, questions courantes, téléchargement.
- [x] La comparaison du bureau et du web dit clairement la limite du navigateur (CORS) : seul, le web n'appelle que les API qui autorisent les pages web ; pour les autres, il faut l'application de bureau, `ufetch serve` ou un relais d'équipe. Le web est présenté comme la porte d'entrée, le bureau comme l'outil complet.
- [x] Un tableau « Quelle version choisir ? » part du besoin : découvrir, tester ses propres API, travailler en équipe, usage quotidien.
- [x] Images en AVIF ou WebP, dimensions réservées, chargées à l'approche ; mouvements coupés si le système le demande.

## Documentation
Modèle à suivre : la documentation de Strapi, <https://docs.strapi.io/cms/quick-start>. On en reprend la disposition et les éléments ci-dessous, avec les couleurs, le logo et les icônes de u-fetch : aucun fichier de Strapi n'est copié.

Disposition :
- [x] Trois colonnes : navigation à gauche, contenu au centre sur une largeur confortable à lire, sommaire de la page à droite. Beaucoup d'espace, bordures fines, un seul accent de couleur.
- [x] Navigation : groupes titrés en petites capitales avec une icône, sous-groupes repliables, page en cours sur un fond teinté. La colonne se replie d'un bouton.
- [x] Pastilles à côté de certaines pages, avec une infobulle : « bureau seulement », « expérimental », « nouveau ».
- [x] Sommaire « Sur cette page » : il suit la lecture, marque la section en cours et se replie. Sur un petit écran, il passe en haut de la page, replié. Dessous, un lien « Modifier cette page ».
- [x] Chemin de la page dans l'en-tête, à côté du logo ; recherche et thème à droite.

Haut de page :
- [x] Grand titre, puis un bouton « Copier en Markdown » dont le menu ouvre aussi le fichier `.md`.
- [x] Encadré « En bref » : deux ou trois phrases qui résument la page, tirées de l'en-tête du fichier markdown.

Contenu :
- [x] Encadrés colorés avec icône et titre : astuce, information, attention, danger, prérequis, réussite. Ils s'écrivent en markdown et se lisent en clair comme en sombre.
- [x] Tutoriels en étapes numérotées et repliables ; chaque étape se coche, et un petit panneau en bas à droite montre l'avancement, gardé dans le navigateur. Sans JavaScript, toutes les étapes restent lisibles.
- [x] Blocs de code colorés, avec un titre (« terminal », nom du fichier) et un bouton de copie ; onglets quand la commande change selon le système.
- [x] Détails repliables, captures en clair et en sombre, lien sur chaque titre.

Bas de page :
- [x] « Et ensuite ? » : cartes numérotées vers les pages utiles, à la fin des tutoriels.
- [x] « Précédent » et « Suivant » en cartes, avec le titre de la page visée, dans l'ordre de la navigation.
- [x] Bouton de retour en haut.

Pages à écrire :
- [x] Un « Démarrage rapide » construit comme celui de Strapi : prérequis, étapes à cocher (installer, première requête, collection, environnement, test, partage par git), puis « Et ensuite ? ».
- [x] Aide complète en markdown, dont un guide de création de plugins : modèle, permissions, essai, distribution.
- [x] FAQ dans une page à part, liée depuis l'accueil et l'en-tête.
- [x] Page « Limites du navigateur », liée depuis la comparaison et la FAQ : ce qu'est CORS, pourquoi une adresse comme `www.google.com` est refusée, comment autoriser le client web dans sa propre API (exemples pour les serveurs courants), et les trois façons de s'en passer.

Non repris : l'assistant IA et le vote « cette page est-elle utile ? », qui demandent un serveur, et le choix de la largeur de lecture.

## Téléchargements et documents légaux
- [x] Page de téléchargement alimentée par `downloads/versions.json` : le système du visiteur en premier, puis les autres, les empreintes et les anciennes versions.
- [x] Conditions d'utilisation (`legal/terms`), confidentialité (`legal/privacy`), licences tierces.

## Application web
- [x] Elle est construite dans `/app/` du même site, par une seule commande.
- [x] La limite est annoncée avant la première erreur, dans la notice d'entrée. Le message d'un envoi bloqué mène à la page « Limites du navigateur » et au téléchargement.

## Vérifications
- [x] Accessibilité (axe-core) de l'accueil, d'une page de documentation, des téléchargements et des pages légales, en clair et en sombre.
- [x] Navigation, langue, thème, sommaire, « Précédent / Suivant » et menu mobile essayés dans un navigateur sans fenêtre, ainsi que les étapes à cocher, la copie du code et la copie en Markdown.
- [x] Lighthouse ≥ 95 en performance, accessibilité et référencement, sur l'accueil et une page de documentation.

## Décisions
- **`apps/docs` et `apps/web` restent deux projets, publiés ensemble** : l'application web a besoin d'une page isolée (mémoire partagée, politique de sécurité stricte, service worker, cœur de 17 Mo), et `ufetch serve` l'embarque sans le site. Les fusionner alourdirait les deux. Ils partagent `packages/ui` et le domaine : le site à la racine, l'application sous `/app/`.
- **Pas de relais public** : les jetons et mots de passe des utilisateurs passeraient par notre serveur, et n'importe qui pourrait attaquer d'autres sites sous notre adresse. Chaque équipe installe le sien.
- **Illustrations du site** : dessinées en SVG et gardées dans le dépôt ; aucun service extérieur ni image sous licence tierce.
- **Pages écrites à la construction** : `src/server.tsx` écrit chaque page en HTML ; React ne reprend que les menus, la recherche et la loupe des captures. Onglets, étapes et copie sont un petit script sans React.
- **`downloads/versions.json`** : `{ "releases": [{ version, channel, date, files: [{ name, system, kind, size, sha256 }] }] }`, le plus récent d'abord. Il est vide tant que rien n'est publié, et la page le dit ; les plans 69 et 70 le rempliront.
- **Captures** : une série par langue (36 images, 2,4 Mo). `yarn workspace @u-fetch/docs shots` les refait ; les noms des collections de démonstration y sont traduits.
- **Licences tierces** : `cargo xtask licenses` écrit la liste livrée dans les paquets, et la construction du site la publie dans `/third-party.txt`.
- **Une commande** : `yarn site:build` construit le site et l'application web dans `/app/`.
- **Mesures** (26/12/2026, Lighthouse mobile, copie locale) : 99 en performance, 100 en accessibilité et en référencement, sur l'accueil et deux pages de documentation.
- **Défaut trouvé en chemin** : fermer un onglet de l'application web en pleine écriture laissait le verrou de SQLite, et la liste des collections s'affichait vide ensuite. Le verrou abandonné est retiré au démarrage, avec un essai qui rejoue ce cas.
