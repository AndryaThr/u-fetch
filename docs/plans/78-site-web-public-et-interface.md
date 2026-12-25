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

## Lot E : site (`apps/docs`), refonte totale
Le site actuel est jugé laid : il est refait de zéro. Seuls restent le contenu markdown, les adresses des pages et la vérification des liens.

### Socle
- [ ] `apps/docs` passe à React, Tailwind et aux composants shadcn de `packages/ui`, avec les mêmes couleurs que l'application.
- [ ] Chaque page est écrite en HTML à la construction : elle se lit sans JavaScript et reste indexable. React n'anime ensuite que le menu, les sélecteurs, la recherche et la galerie.
- [ ] Les adresses actuelles ne changent pas ; `verify.mjs` contrôle toujours les liens internes dans les trois langues.

### En-tête et pied de page
- [ ] En-tête : icône et nom de l'application, documentation, téléchargements, FAQ, recherche, et un bouton bien visible « Ouvrir l'application web ».
- [ ] Thème clair, sombre ou système : choix gardé d'une visite à l'autre, sans éclair de la mauvaise couleur au chargement.
- [ ] Langue choisie dans une liste déroulante (anglais, français, espagnol), qui ouvre la même page dans l'autre langue.
- [ ] Sur un petit écran, la navigation tient dans un menu.
- [ ] Pied de page : documentation, téléchargements, code source, conditions, confidentialité, licences.

### Page d'accueil
- [ ] Première vue : ce que fait u-fetch en une phrase, une grande capture de l'application, « Télécharger » et « Ouvrir l'application web ».
- [ ] Captures réelles : requête et réponse, collections et git, temps réel, automatisations, tests de charge, thèmes. Chacune existe en clair et en sombre, et suit le thème du site.
- [ ] Un script prend les captures avec les collections d'`examples/demo`, dans un navigateur sans fenêtre : elles se refont en une commande et ne montrent aucune donnée personnelle.
- [ ] Images d'ambiance créées pour le site (fond de la première vue, illustrations des sections), en SVG quand c'est possible, en clair et en sombre.
- [ ] Sections : fonctions principales, protocoles pris en charge, données gardées sur la machine, comparaison du bureau et du web, questions courantes, téléchargement.
- [ ] La comparaison du bureau et du web dit clairement la limite du navigateur (CORS) : seul, le web n'appelle que les API qui autorisent les pages web ; pour les autres, il faut l'application de bureau, `ufetch serve` ou un relais d'équipe. Le web est présenté comme la porte d'entrée, le bureau comme l'outil complet.
- [ ] Un tableau « Quelle version choisir ? » part du besoin : découvrir, tester ses propres API, travailler en équipe, usage quotidien.
- [ ] Images en AVIF ou WebP, dimensions réservées, chargées à l'approche ; mouvements coupés si le système le demande.

### Documentation
Modèle à suivre : la documentation de Strapi, <https://docs.strapi.io/cms/quick-start>. On en reprend la disposition et les éléments ci-dessous, avec les couleurs, le logo et les icônes de u-fetch : aucun fichier de Strapi n'est copié.

Disposition :
- [ ] Trois colonnes : navigation à gauche, contenu au centre sur une largeur confortable à lire, sommaire de la page à droite. Beaucoup d'espace, bordures fines, un seul accent de couleur.
- [ ] Navigation : groupes titrés en petites capitales avec une icône, sous-groupes repliables, page en cours sur un fond teinté. La colonne se replie d'un bouton.
- [ ] Pastilles à côté de certaines pages, avec une infobulle : « bureau seulement », « expérimental », « nouveau ».
- [ ] Sommaire « Sur cette page » : il suit la lecture, marque la section en cours et se replie. Sur un petit écran, il passe en haut de la page, replié. Dessous, un lien « Modifier cette page ».
- [ ] Chemin de la page dans l'en-tête, à côté du logo ; recherche et thème à droite.

Haut de page :
- [ ] Grand titre, puis un bouton « Copier en Markdown » dont le menu ouvre aussi le fichier `.md`.
- [ ] Encadré « En bref » : deux ou trois phrases qui résument la page, tirées de l'en-tête du fichier markdown.

Contenu :
- [ ] Encadrés colorés avec icône et titre : astuce, information, attention, danger, prérequis, réussite. Ils s'écrivent en markdown et se lisent en clair comme en sombre.
- [ ] Tutoriels en étapes numérotées et repliables ; chaque étape se coche, et un petit panneau en bas à droite montre l'avancement, gardé dans le navigateur. Sans JavaScript, toutes les étapes restent lisibles.
- [ ] Blocs de code colorés, avec un titre (« terminal », nom du fichier) et un bouton de copie ; onglets quand la commande change selon le système.
- [ ] Détails repliables, captures en clair et en sombre, lien sur chaque titre.

Bas de page :
- [ ] « Et ensuite ? » : cartes numérotées vers les pages utiles, à la fin des tutoriels.
- [ ] « Précédent » et « Suivant » en cartes, avec le titre de la page visée, dans l'ordre de la navigation.
- [ ] Bouton de retour en haut.

Pages à écrire :
- [ ] Un « Démarrage rapide » construit comme celui de Strapi : prérequis, étapes à cocher (installer, première requête, collection, environnement, test, partage par git), puis « Et ensuite ? ».
- [ ] Aide complète en markdown, dont un guide de création de plugins : modèle, permissions, essai, distribution.
- [ ] FAQ dans une page à part, liée depuis l'accueil et l'en-tête.
- [ ] Page « Limites du navigateur », liée depuis la comparaison et la FAQ : ce qu'est CORS, pourquoi une adresse comme `www.google.com` est refusée, comment autoriser le client web dans sa propre API (exemples pour les serveurs courants), et les trois façons de s'en passer.

Non repris : l'assistant IA et le vote « cette page est-elle utile ? », qui demandent un serveur, et le choix de la largeur de lecture.

### Téléchargements et documents légaux
- [ ] Page de téléchargement alimentée par `downloads/versions.json` : le système du visiteur en premier, puis les autres, les empreintes et les anciennes versions.
- [ ] Conditions d'utilisation (`legal/terms`), confidentialité (`legal/privacy`), licences tierces.

### Application web
- [ ] Elle est construite dans `/app/` du même site, par une seule commande.
- [ ] La limite est annoncée avant la première erreur, dans la notice d'entrée. Le message d'un envoi bloqué mène à la page « Limites du navigateur » et au téléchargement.

### Vérifications
- [ ] Accessibilité (axe-core) de l'accueil, d'une page de documentation, des téléchargements et des pages légales, en clair et en sombre.
- [ ] Navigation, langue, thème, sommaire, « Précédent / Suivant » et menu mobile essayés dans un navigateur sans fenêtre, ainsi que les étapes à cocher, la copie du code et la copie en Markdown.
- [ ] Lighthouse ≥ 95 en performance, accessibilité et référencement, sur l'accueil et une page de documentation.

## Lot F : serveur de test et données de démonstration
- [x] Le serveur de test couvre tout ce que l'application sait faire.
- [x] Des collections de démonstration appellent chacun de ses endpoints ; elles sont livrées dans `dist` et présentes sur le web en développement.

## Lot G : builds et déploiement (préparés, non lancés)
- [ ] Workflows et actions sur le modèle de turbodl : `package`, `deploy-docs`, `release`, `nightly`, `vps-ssh`, `publish-downloads`, `versions.json`.

## Lot H : téléchargements et gros fichiers (web et app)
Aujourd'hui, un lien de téléchargement est traité comme une requête ordinaire : la réponse est reçue en entier, puis enregistrée à la main.

### Avertissement avant un gros fichier
- [ ] Quand la taille annoncée (`Content-Length`) dépasse un seuil réglable, 100 Mo par défaut, la réception se met en pause dès les en-têtes et un avertissement s'affiche : nom, type et taille du fichier.
- [ ] Trois choix : « Enregistrer dans un fichier », « Recevoir quand même », « Annuler ». Sur le web, l'avertissement donne aussi la place libre du navigateur, et le dit si elle ne suffit pas.
- [ ] Taille non annoncée : le même avertissement s'affiche quand la quantité reçue passe le seuil.
- [ ] Le temps passé devant l'avertissement ne compte pas dans le délai de la requête.
- [ ] Aucun avertissement là où personne ne peut répondre : `ufetch`, automatisations, tests de charge.

### Délai
- [ ] Le délai par défaut (30 s) ne coupe plus un fichier qui arrive encore : une fois les en-têtes reçus, il ne compte que le temps sans aucune donnée. Un délai choisi par l'utilisateur garde son sens actuel, la durée totale.
- [ ] L'erreur de délai dit combien a été reçu et mène au réglage.

### Réception et enregistrement
- [ ] « Envoyer et enregistrer » : écrit directement dans le fichier choisi, sans garder la réponse en mémoire.
- [ ] Avancement : quantité reçue, total s'il est connu, débit, temps restant.
- [ ] Nom proposé : `Content-Disposition` (`filename*` puis `filename`), sinon la fin de l'URL, sinon `response` avec l'extension du type. Les chemins et les caractères interdits sont retirés du nom reçu.
- [ ] Après une annulation ou une coupure, ce qui a été reçu reste consultable et enregistrable, marqué « incomplet ». La réception reprend si le serveur l'accepte (`Range` avec `If-Range`) ; sinon elle recommence, et l'interface le dit.

### Mémoire et disque
- [ ] Une grosse réponse n'est plus relue en entier à la fin : l'historique n'en lit que ce qu'il garde (1 Mo), la décompression se fait par morceaux. Au-delà d'une limite, les scripts et les tests reçoivent un message clair à la place du body.
- [ ] Au démarrage, les dossiers `bodies-*` laissés par une application tuée sont supprimés ; ceux d'une application encore ouverte sont gardés.

### Affichage
- [ ] Une réponse binaire s'ouvre sur une fiche (nom, type, taille, « Enregistrer ») au lieu d'un texte illisible ; la vue « Hex » parcourt tout le fichier.
- [ ] Aperçu des images et des PDF, sans script ni accès au réseau.
- [ ] Les flux de texte sans événements (NDJSON, texte envoyé par morceaux) s'affichent au fil de l'eau ; un flux sans fin se lit et s'arrête en gardant ce qui est arrivé.

### Vérifications
- [ ] Serveur de test : fichier de taille choisie, avec et sans `Content-Length`, lent, coupé en route, avec reprise, et flux sans fin ; chaque route est appelée dans `examples/demo`.
- [ ] Un fichier de 2 Go s'enregistre sur le bureau et sur le web avec une mémoire stable, et son empreinte est la bonne.
- [ ] Aide mise à jour dans les trois langues.

## Lot I : version web réduite à l'essentiel
Remplace le premier point du lot D : le web ne montre plus les fonctions avancées pour les expliquer, il ne les montre plus.

- [ ] Gardé : collections et dossiers, requêtes HTTP (méthode, URL, paramètres, en-têtes, body), authentification, variables et environnements, réponse (corps, en-têtes, cookies, temps), historique, recherche, import et export.
- [ ] Retiré de l'interface web : automatisations, scripts et tests, temps réel, gRPC, SOAP, LLM, MCP, tests de charge, capture, plugins, git, matrice d'environnements, inspection réseau, réglages avancés d'une requête.
- [ ] Authentification : aucune, Basic, Bearer, clé d'API et OAuth 2. Les autres restent sur le bureau.
- [ ] Les paramètres tiennent dans un petit panneau : mode clair, sombre ou système, langue, schéma de couleurs, accent, densité et taille du texte. Ni page de paramètres, ni éditeur de schémas.
- [ ] Une seule entrée « Plus de fonctions dans l'application de bureau » donne la liste et le lien de téléchargement.
- [ ] Rien n'est perdu : une collection qui contient des éléments avancés s'ouvre, ils sont marqués « bureau seulement » et leurs fichiers ne changent pas. Une requête qui a des scripts l'annonce et part sans les exécuter ; une authentification absente du web bloque l'envoi avec une explication.
- [ ] Le web reprend l'apparence du bureau : styles, bordures, arrondis, espacement, sélecteurs, rail, onglets et zones redimensionnables. Mêmes composants de `packages/ui`, sans copie.
- [ ] Le code des fonctions retirées n'est plus chargé par la page ; taille mesurée avant et après.
- [ ] La notice d'entrée, la comparaison du site et l'aide suivent cette liste, dans les trois langues.

## Lot J : application de bureau, corrections et finitions

### Corrections
- [ ] Le changement de mode échoue avec « Field “general.colorScheme” is invalid: string expected. ». Cause : un `settings.yaml` écrit avant ce plan contient l'ancienne forme (`light` et `dark`). Elle est convertie à la lecture et au contrôle, mais pas dans le texte réécrit : `update` (`crates/uf-core/src/settings.rs`) refuse alors toute modification, pas seulement le mode, jusqu'à ce qu'un schéma soit choisi. Convertir avant d'écrire, et de même à l'export et à l'import.
- [ ] Tests : avec un ancien fichier, changer le mode, changer un autre réglage, réinitialiser, exporter et importer.
- [ ] Éditeur de schémas de couleurs : les noms des couleurs (`bg-subtle`, `method.get`, `string`…) s'affichent en code brut. Leur donner un nom traduit, avec l'identifiant en infobulle ; de même dans les alertes de contraste. « (copie) » et le nom proposé par défaut suivent aussi la langue.
- [ ] Un test échoue si une couleur n'a pas de nom dans l'une des trois langues.

### Connexion aux dépôts git
Prévu au plan 21 et jamais fait : `git` est lancé sans terminal, donc une clé SSH à passphrase non chargée dans l'agent échoue, ou attend une réponse que personne ne voit.

- [ ] Quand git ou SSH pose une question (passphrase, nom d'utilisateur, mot de passe), une fenêtre de l'application la montre, avec le dépôt et la clé concernés, et transmet la réponse (`GIT_ASKPASS`, `SSH_ASKPASS` avec `SSH_ASKPASS_REQUIRE=force`).
- [ ] Un gestionnaire d'identifiants déjà configuré garde la priorité ; l'agent SSH et les clés déjà chargées servent sans question.
- [ ] Case « Charger la clé dans l'agent SSH », proposée seulement si un agent tourne.
- [ ] Première connexion à un serveur SSH : l'empreinte est affichée et doit être acceptée. Une empreinte qui a changé est refusée, avec une explication.
- [ ] Le fetch automatique ne pose jamais de question : il échoue vite, et la barre git montre « connexion requise » ; un clic lance la demande.
- [ ] « Annuler » arrête l'opération et le processus git ; aucune ne reste bloquée. Un refus donne un message clair et permet de réessayer.
- [ ] La réponse n'est ni enregistrée, ni écrite dans les journaux, la console ou les arguments d'un processus. L'échange entre git et l'application passe par un canal local protégé par un jeton à usage unique.
- [ ] Tests avec un serveur SSH local et des clés jetables : bonne et mauvaise passphrase, annulation, serveur inconnu, empreinte changée, fetch automatique. Aucune clé ni aucun agent de l'utilisateur n'est touché.
- [ ] Aide mise à jour dans les trois langues.

### Onglets
- [ ] Les onglets se réordonnent par glisser-déposer, avec un repère à l'endroit du dépôt. L'ordre est gardé au redémarrage ; les onglets épinglés restent entre eux. Bureau seulement.
- [ ] Même action au clavier et dans le clic droit : déplacer à gauche, déplacer à droite.

### Apparence
- [ ] Arrondi des bordures réglable, de 0 à 16 px, avec aperçu ; il s'applique aux boutons, champs, cartes et fenêtres.
- [ ] Espace entre les zones réglable, de 0 à 16 px, avec aperçu.
- [ ] Les deux partent de la valeur du style choisi (« Automatique ») et se réinitialisent.
- [ ] Langue choisie dans une liste déroulante, sur le bureau et sur le web.

### Animations
- [ ] Quelques transitions courtes (100 à 200 ms) : ouverture des fenêtres et des menus, dossiers de l'arbre, onglets ouverts, fermés ou déplacés, volets repliés, arrivée de la réponse, messages. Bureau seulement.
- [ ] Rien ne retarde une action ni ne bouge pendant la saisie ou le défilement ; aucune animation si le système demande de les réduire.

## Décisions
- **Schéma** : un schéma `x` est la paire de fichiers `x-light` et `x-dark`. Le format des fichiers ne change pas ; un thème personnel sans suffixe reste utilisable.
- **Serveur de mock** : retiré de l'interface seulement. `ufetch mock` et le cœur le gardent.
- **Composants** : ceux de shadcn quand ils existent (Radix), repris dans `packages/ui/src/ui`.
- **Notice d'entrée du web** : acceptée une fois par navigateur ; rien n'est écrit avant. Le bandeau permanent disparaît : il ne revient que pour un refus CORS ou un stockage presque plein.
- **Version web réduite** : elle vaut pour la page seule et pour la page avec un relais, qui ne sert plus qu'à joindre les API sans CORS. `ufetch serve` garde l'interface complète : son cœur tourne sur la machine de l'utilisateur.
- **Git sur le web** : absent, avec ou sans relais (lot I).
- **Adresses relatives** : la même construction du web vit à la racine d'un agent et sous `/app/` du site.
- **Rechargement du web** : les fichiers encore tenus par la page qui se ferme sont attendus ; avant, la liste des collections pouvait paraître vide.
- **Serveur de test** : `yarn demo` l'ouvre sur des ports fixes (4010 à 4020). Il accepte alors les pages web de cette machine seulement ; ailleurs, CORS reste fermé.
- **Démonstration** : sept collections dans `examples/demo`. Un test échoue si une route du serveur n'y est pas appelée ; un autre joue chaque requête et chaque automatisation avec `ufetch run`. gRPC, MQTT et MCP y passent par des automatisations.
- **Démonstration dans `dist`** : `cargo xtask demo`, appelé à la fin de `cargo xtask package`, les copie dans `portable/data/demo` si elles n'y sont pas. Les archives et les installeurs ne les contiennent pas.
- **`apps/docs` et `apps/web` restent deux projets, publiés ensemble** : l'application web a besoin d'une page isolée (mémoire partagée, politique de sécurité stricte, service worker, cœur de 17 Mo), et `ufetch serve` l'embarque sans le site. Les fusionner alourdirait les deux. Ils partagent `packages/ui` et le domaine : le site à la racine, l'application sous `/app/`.
- **Gros fichiers** : l'avertissement vient avant toute autre mesure ; rien de volumineux n'est reçu sans accord. Le seuil se règle, et 0 le désactive.
- **Pas de relais public** : les jetons et mots de passe des utilisateurs passeraient par notre serveur, et n'importe qui pourrait attaquer d'autres sites sous notre adresse. Chaque équipe installe le sien.
- **Illustrations du site** : dessinées en SVG et gardées dans le dépôt ; aucun service extérieur ni image sous licence tierce.

## État au 26/12/2026
En pause, à la demande : lots A, B, C, D et F terminés ; lots E (site), G (déploiement), H (téléchargements), I (web réduit) et J (finitions du bureau) à faire. Le lot J commence par la correction de `general.colorScheme`, qui bloque tous les réglages. Restent aussi les vérifications finales (tests complets, tests de bout en bout du bureau). `dist` contient les lots A, B, C, D et F. Rien n'a été vérifié sous Linux.
