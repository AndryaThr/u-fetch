# 79 : Panneau latéral droit, notes d'équipe et confort d'édition

**Phase** P9 · **Statut** fait · **Dépend de** 17, 18, 21, 37, 77, 83, 84

## But
Garder à portée de main ce qui entoure l'élément ouvert : notes, code, git, historique. Rendre plus lisibles les variables, les tableaux, les erreurs et les réponses.

Composants : ceux de shadcn (Tabs, Resizable, Tooltip, Dropdown Menu, Alert, Dialog, Badge, Collapsible, Scroll Area), repris dans `packages/ui/src/ui` ; ceux qui existent déjà servent d'abord.

## Ordre
B et D d'abord : petits, et utiles tous les jours. Puis C, H, E, F, G et A.

## Lot A : panneau latéral droit
- [x] Colonne à droite du contenu, fermée par défaut. Un bouton de l'en-tête et un raccourci l'ouvrent ; largeur, état et section choisie sont conservés.
- [x] Il suit l'onglet actif : requête, dossier, collection ou automatisation. Sans élément ouvert, il montre le projet.
- [x] Sur une fenêtre étroite, il passe par-dessus le contenu au lieu de l'écraser.
- [x] Rien n'est calculé tant qu'il est fermé, ni pour une section cachée.

### Sections
- [x] **Infos** : description (lot F), adresse après remplacement des variables, authentification et en-têtes hérités avec leur origine, variables employées et leur valeur (secrets masqués).
- [x] **Notes** : voir plus bas. Une pastille donne le nombre de notes ouvertes.
- [x] **Code** : la requête en cURL, JavaScript, Python, etc. Suit les modifications en direct ; langage retenu ; bouton de copie. Reprend le générateur existant, dont la fenêtre disparaît.
- [x] **Git** : état du fichier ouvert, derniers commits qui l'ont changé, auteur, différence avec la version commitée, retour à une version. Reprend les commandes de l'historique d'un élément.
- [x] **Historique** : derniers envois de cette requête (statut, durée, date). Un clic rouvre la réponse ; deux envois se comparent.

### Autres idées retenues
- [x] **Avant d'envoyer** (dans Infos) : variables non définies, secret écrit en clair, authentification incomplète, adresse invalide. Chaque remarque mène au champ.
- [x] **Utilisée par** (dans Infos) : automatisations, tests de charge et scripts qui citent cette requête, pour savoir ce qu'un changement touche.
- [x] **Tendance** (dans Historique) : petite courbe des durées des derniers envois, et part des échecs.
- [x] **Réponse épinglée** (dans Historique) : une réponse de référence reste affichée à côté des nouvelles, avec les différences.
- [x] **Assistant** : section présente seulement si l'assistant local est activé.

### Notes d'équipe
- [x] Une note vise le projet, un dossier, une requête, une automatisation, ou un champ précis (URL, en-tête, body).
- [x] Une note par fichier, `notes/<ulid>.note.yaml` : deux personnes qui écrivent en même temps n'ont pas de conflit. Elle désigne son élément par son `id`, donc suit un renommage ou un déplacement.
- [x] Réponses, « Résolue » ; filtres : ouvertes, résolues, tout le projet.
- [x] Éditeur riche pour les notes et les réponses : gras, italique, barré, titres, listes, cases à cocher, citations, liens, code en ligne et blocs de code colorés, tableaux. Petite barre d'outils, menu `/`, raccourcis habituels ; le markdown tapé ou collé est mis en forme aussitôt.
- [x] `@` cite une personne (auteurs du dépôt), `#` une requête ou un dossier, `{{` une variable. Une citation d'élément suit son renommage et s'ouvre au clic.
- [x] Le fichier garde du markdown lisible dans une revue de code, jamais du HTML. Ouvrir une note sans la modifier ne change pas son fichier ; ce que l'éditeur ne sait pas représenter reste intact, et un bouton montre le markdown.
- [x] Un brouillon non envoyé est conservé si le panneau ou l'application se ferme.
- [x] Un collage est nettoyé : ni script, ni style, ni image distante. Un lien demande confirmation avant d'ouvrir le navigateur.
- [x] L'auteur et la date viennent de git, pas du fichier ; une note non commitée est marquée « pas encore partagée ». Hors d'un dépôt, elle reste locale au dossier.
- [x] Les notes se partagent par commit et push ; après un pull, les nouvelles sont signalées.
- [x] La recherche de secrets avant commit lit aussi les notes, et l'interface rappelle qu'elles sont visibles par tous.
- [x] Une note dont l'élément a disparu reste lisible dans la vue du projet.
- [x] Format documenté, schéma JSON, `ufetch fmt` à jour.

## Lot B : barre latérale et onglets
- [x] Le bouton qui déplie le rail quitte le menu : petit bouton rond, en position absolue sur la ligne de droite du rail, visible au survol et au focus clavier.
- [x] Les onglets ouverts gardent leur largeur quand on en ouvre d'autres.
- [x] Quand ils dépassent la largeur, le bouton **+** devient un bouton de liste avec le nombre d'onglets cachés. La liste montre les onglets cachés (icône ou méthode, nom, collection, fermeture), un filtre s'ils sont nombreux, et « Nouvel onglet » en haut.
- [x] L'onglet actif reste toujours visible. Compatible avec le glisser-déposer (plan 84).

## Lot C : variables et tableaux

### Variables
- [x] `{{nom}}` s'affiche comme une pastille colorée portant seulement le nom, sans accolades. Couleur et icône selon l'état : définie, secrète, dynamique, non définie.
- [x] Le texte ne change pas : fichiers, copie, collage, recherche et envoi gardent `{{nom}}`. Les accolades reviennent quand le curseur entre dans la pastille.
- [x] Survol : valeur, origine, et lien pour la modifier. Taper `{{` propose les variables.
- [x] Même rendu partout : URL, paramètres, en-têtes, body, authentification, automatisations. Les champs simples affichent les pastilles au repos et n'ouvrent un éditeur qu'au focus, pour ne pas ralentir les longs tableaux.
- [x] Lisible par un lecteur d'écran (« variable nom ») et reconnaissable sans la couleur.

### Tableaux des paramètres et des en-têtes
Aujourd'hui, la ligne vide d'ajout répète les titres des colonnes et se confond avec eux.

- [x] Titres sur un fond distinct, en petites capitales ; lignes avec bordures et champs visibles.
- [x] La ligne vide est remplacée par un bouton « Ajouter un paramètre » (ou « un en-tête »). Entrée sur la dernière ligne en ajoute une ; coller plusieurs lignes les crée toutes.
- [x] Tableau vide : une phrase et le bouton, sans grille.
- [x] Description masquée par défaut, affichable par un bouton ; elle reste visible si une ligne en a une.
- [x] Lignes désactivées atténuées, lignes réordonnables, en-têtes ajoutés automatiquement visibles dans un bloc repliable.
- [x] Même composant pour les paramètres, les en-têtes, les formulaires et les variables.

## Lot D : erreurs
- [x] Le bandeau d'erreur se ferme avec un bouton ou Échap ; il disparaît aussi quand l'action réussit.
- [x] « Détails » ouvre une fenêtre : code, message technique, fichier ou adresse, cause d'origine, bouton de copie. Le bouton n'existe que si l'erreur apporte autre chose que son message.
- [x] Les secrets sont masqués dans les détails et dans la copie.
- [x] Plusieurs erreurs ne s'écrasent plus : la dernière s'affiche, avec le nombre des autres.
- [x] Même composant pour les erreurs des fenêtres et des volets.

## Lot E : format des réponses
- [x] Menu « Format » dans la barre de la réponse : indentation (2 ou 4 espaces, tabulation), retour à la ligne, numéros de ligne, tri des clés JSON, mise en forme automatique.
- [x] Le choix vaut pour la réponse affichée ; « Garder par défaut » l'écrit dans les paramètres (`response.*`). Le retour à la ligne des réponses se sépare de celui de l'éditeur.
- [x] Les grandes réponses, mises en forme par le cœur, suivent les mêmes réglages.
- [x] Copier et enregistrer proposent « tel que reçu » ou « mis en forme ».

## Lot F : descriptions
Le champ `docs` existe déjà dans les fichiers et dans la documentation générée, mais rien ne permet de l'écrire dans l'application.

- [x] Description en markdown pour une collection, un dossier, une requête de tout protocole et une automatisation. Le format des fichiers ne change pas.
- [x] Modifiable dans la vue de la collection et dans la section « Infos », avec le même éditeur riche que les notes ; lecture, puis édition au clic.
- [x] Première ligne en infobulle dans l'arbre ; texte trouvé par la recherche.
- [x] Les descriptions importées (Postman, OpenAPI) s'affichent au même endroit.

## Lot G : aperçu des pages web
Aujourd'hui, l'aperçu de `www.facebook.com` n'a ni image ni style. Deux causes : la page est affichée sans son adresse d'origine, donc ses liens relatifs ne mènent nulle part ; et la politique de sécurité de l'application interdit à une réponse de joindre un autre serveur.

- [x] Par défaut, rien n'est chargé, et l'aperçu le dit : « Images et styles non chargés », avec un bouton « Charger ». Un réglage permet de toujours charger pour un site choisi.
- [x] Les ressources (images, styles, polices) sont demandées par le cœur, avec les réglages réseau de la requête (proxy, certificats), l'adresse finale de la page et sa balise `<base>`. L'aperçu lui-même n'a toujours aucun accès au réseau.
- [x] Ni cookies, ni authentification ne partent avec ces demandes. Une page publique ne peut pas faire joindre une adresse locale ou privée. Nombre, taille et durée sont limités.
- [x] Les scripts restent coupés, sauf réglage existant. Une page construite par ses scripts, comme Facebook, peut donc rester incomplète : l'aperçu l'explique et propose « Ouvrir dans le navigateur ».
- [x] Les demandes figurent dans l'inspection réseau, avec celles qui ont échoué.
- [x] Web : même chose dans la limite de CORS ; ce qui est refusé est compté et expliqué.

## Lot H : paramètres et choix de fichiers

### Listes sans JSON
Aujourd'hui, sept paramètres se modifient en écrivant du JSON dans une zone de texte. Chacun devient une liste lisible, avec un bouton **+** qui ouvre les champs à remplir.

- [x] **Raccourcis clavier** : action choisie dans une liste avec recherche, touches enregistrées en les pressant ; un conflit est signalé avant d'enregistrer. Toutes les actions sont visibles, avec leur raccourci d'origine et « Réinitialiser ».
- [x] **Hôtes ignorés** (capture) et **exceptions du proxy** : un hôte par ligne, vérifié à la saisie ; exemple des formes acceptées.
- [x] **En-têtes par défaut** : le tableau du lot C.
- [x] **Résolution DNS** : hôte et adresse.
- [x] **Autorités de certification** : fichier et hôtes concernés.
- [x] **Certificats client** : hôtes, puis certificat et clé, ou fichier PFX ; phrase de passe gardée comme secret, jamais affichée.
- [x] Un seul composant pour toutes : ajouter, modifier, supprimer avec « Annuler », réordonner si l'ordre compte, liste vide expliquée. Une erreur s'affiche sous le champ concerné et rien n'est enregistré tant qu'elle reste.
- [x] Le format de `settings.yaml` ne change pas. « Modifier en JSON » reste disponible pour les longues listes.
- [x] Même traitement pour les saisies de ce genre ailleurs : fichiers joints à une requête (SOAP, GraphQL), dossiers et fichiers surveillés, cookies. Relever au début du lot les zones de texte qui attendent une liste.

### Choix d'un fichier ou d'un dossier
- [x] Un seul champ partout : chemin écrit à la main, bouton « Parcourir » qui ouvre la fenêtre du système (Windows, macOS, Linux), et glisser-déposer. Types de fichiers filtrés selon l'usage.
- [x] **Dossier des collections** : ce champ remplace la saisie seule. La valeur d'origine suit le système : le dossier personnel de l'utilisateur, affiché en entier et non sous la forme `~`.
- [x] Le chemin écrit est vérifié : existe, est bien un dossier, accepte l'écriture. S'il n'existe pas, l'application propose de le créer.
- [x] Changer ce dossier ne déplace rien : l'interface le dit, et les collections déjà ouvertes le restent.
- [x] « Ouvrir dans l'explorateur » et dossiers récents à côté du champ.
- [x] Un fichier pris dans une collection s'écrit en chemin relatif. S'il est en dehors, l'application propose de l'y copier, pour que l'équipe l'ait aussi ; jamais pour une clé privée ou un certificat client.
- [x] `ufetch serve` : la fenêtre du système n'existe pas dans un navigateur ; la saisie à la main reste, avec les sous-dossiers proposés pendant la frappe.

## Version web
La version web réduite (plan 83) reprend les lots B, C, D, E et F. Son panneau droit ne garde que « Infos », « Code » et « Historique ».

## Vérifications
- [x] Listes : un `settings.yaml` existant s'ouvre, se modifie et s'enregistre sans perdre un champ ; raccourcis en conflit, hôte invalide et chemin absent essayés. Aucun test n'ouvre la fenêtre du système.
- [x] Textes et aide en trois langues ; clavier et axe-core sur chaque nouvel écran, en clair et en sombre.
- [x] Un fichier qui contient des variables, ouvert puis enregistré sans changement, reste identique à l'octet près.
- [x] Notes : deux clones écrivent chacun une note, commit, push, pull ; aucun conflit, les deux notes sont visibles des deux côtés.
- [x] Éditeur riche : aller-retour sans perte d'un corpus de markdown (dont des descriptions importées de Postman et d'OpenAPI), collage hostile, clavier et lecteur d'écran.
- [x] Aperçu : serveur de test avec images, styles, polices, `<base>`, redirection et lien vers une adresse locale (refusé).
- [x] Frappe et défilement aussi rapides qu'avant avec 200 en-têtes contenant des variables, et avec le panneau ouvert.

## Décisions
- **Description et note** : la description dit ce qu'est l'élément et reste dans son fichier ; une note est une discussion qu'on peut résoudre, dans un fichier à part.
- **Éditeur riche** : Tiptap (ProseMirror, licence MIT), habillé avec les composants shadcn et chargé seulement à la première édition. CodeMirror reste l'éditeur du code. À confirmer au début du lot par l'essai d'aller-retour en markdown ; s'il perd du texte, choisir une autre bibliothèque.
- **Pas de date dans les fichiers** : règle du format. L'auteur et la date d'une note viennent de git ; un historique réécrit peut donc les changer.
- **Panneau, pas fenêtres** : le générateur de code quitte sa fenêtre ; l'historique complet et git gardent la leur, ouverte depuis le panneau.
- **Aperçu fermé par défaut** : ouvrir une réponse ne doit pas prévenir un tiers.
- **Fichier déposé** (lot H) : sous Windows, la page ne reçoit pas le chemin d'un fichier déposé, seulement son contenu. Dans une collection, il est donc copié dans `files/` ; ailleurs, l'application le dit et propose « Parcourir ». Le glisser-déposer natif de Tauri rendrait le chemin, mais couperait celui des onglets et de l'arbre.
- **Contrôle des listes** : fait par le cœur à l'enregistrement (`setting_lists.rs`), pas à la lecture : un fichier écrit à la main garde ses entrées.
- **Phrase de passe d'un certificat** : gardée comme variable globale secrète, dont le nom va dans `passphraseSecret`.
- **Listes déjà lisibles, laissées telles quelles** : arguments d'un serveur MCP (un par ligne), import de cookies au format Netscape (texte à coller).
- **Éditeur et markdown** : l'aller-retour passe par mdast, pas par l'extension markdown de Tiptap : un bloc non modifié garde ses octets, un markdown inconnu reste tel quel.
- **Réponses à une note** : chacune est son propre fichier avec `replyTo`, pour que deux réponses simultanées ne soient pas un conflit.
- **Citations** : un élément est un lien `#item:<id>` ; une personne est du texte simple (`@nom`), car git n'a pas d'identifiant stable.
- **Notes nouvelles** : comparées aux identifiants déjà lus sur ce poste. À la première ouverture d'un projet, tout est tenu pour lu.
- **Adresse affichée** : calculée par le cœur, qui y masque les secrets.
- **Vitesse mesurée** (200 en-têtes à deux variables, vrai navigateur) : une frappe s'affiche en 29 ms panneau fermé, 27 à 30 ms panneau ouvert ; défilement à 10 ms par image dans les deux cas. Pas de mesure d'avant le lot C pour comparer.
- **Aperçu, qui demande quoi** : le cœur demande les ressources et les écrit en `data:` dans la page. Une page n'atteint rien de plus proche de l'utilisateur qu'elle : publique, elle n'atteint ni le réseau local ni cette machine ; servie par `localhost`, elle atteint tout. L'adresse vérifiée est celle qui est jointe, et chaque redirection est revérifiée.
- **Limites de l'aperçu** : 200 ressources, 5 Mo chacune, 25 Mo en tout, 40 Mo pour la page rendue, 5 redirections, 20 secondes.
- **Toujours charger** : `response.previewSites`, une liste d'hôtes ; `*.domaine` vaut pour les sous-domaines.
- **Aperçu dans le navigateur** : il suit lui-même les redirections et applique ses propres règles aux adresses locales. Un refus CORS et un serveur injoignable y sont indiscernables : l'application compte les deux et explique la limite.
