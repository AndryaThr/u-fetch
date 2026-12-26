# 80 : Feedback, serveur du site et administration

**Phase** P9 · **Statut** fait (déploiement préparé, jamais lancé) · **Dépend de** 69, 71, 73, 75, 78, 81

## But
Recevoir les retours des utilisateurs depuis l'application de bureau et le web, les trier dans une page d'administration, et suivre les téléchargements et la fréquentation du site. Le tout sur `u-fetch.herilanto.com`, avec un petit serveur, sans service tiers.

| Adresse | Contenu |
|---|---|
| `/` | site et documentation (plan 81) |
| `/app/` | application web |
| `/admin/` | administration |
| `/api/` | serveur de ce plan |

**Rien n'est collecté sur l'application de bureau.** Elle n'envoie rien d'elle-même. Un feedback part seulement quand l'utilisateur l'écrit et clique sur « Envoyer ». Aucune mesure n'est faite dans l'application de bureau, ni dans `ufetch`, ni dans `ufetch serve`.

## Lot A : serveur (`apps/api`)
- [x] Un seul binaire Rust (`axum`, déjà employé par `ufetch serve`), avec SQLite embarqué : un seul processus, un seul fichier de données, rien d'autre à installer. Il écoute sur `127.0.0.1` ; le serveur web du VPS lui passe `/api/`.
- [x] Routes publiques : envoyer un feedback, compter une page vue, télécharger un paquet, état du service. Tout le reste demande une session d'administration.
- [x] Schéma versionné, migré au démarrage après une copie de la base.
- [x] Réglages par variables d'environnement ; le serveur refuse de démarrer si l'un manque ou est trop faible. Aucun secret dans le dépôt.
- [x] Journaux sans adresse IP, sans texte de feedback, sans e-mail.
- [x] `yarn` lance le tout en développement, avec des données d'exemple et un compte local ; aucune donnée d'exemple en production.

## Lot B : envoyer un feedback (bureau et web)
- [x] Entrée « Envoyer un feedback » dans l'aide et le rail, dans la palette, sur le site, et dans la fenêtre « Détails » d'une erreur (plan 79, lot D), qui remplit le formulaire.
- [x] Type au choix : bug, amélioration, remarque, autre. Titre, message, et e-mail facultatif, demandé seulement pour une réponse.
- [x] Pour un bug : étapes, résultat attendu, résultat obtenu.
- [x] Informations techniques (version, système, langue) dans une case à part, avec leur valeur exacte affichée avant l'envoi. Sur le bureau, cette case est décochée au départ : seul part ce que l'utilisateur a écrit ou coché. Jamais d'URL, de requête, de réponse, de variable ni de nom de collection ajoutés automatiquement.
- [x] Un texte qui ressemble à un secret est signalé avant l'envoi (règles de la recherche de secrets existante).
- [x] Après l'envoi : un numéro de suivi, à donner pour demander la suppression.
- [x] Hors ligne ou serveur absent : le brouillon est gardé et rien ne part plus tard sans un nouveau clic.
- [x] Pas de pièce jointe dans cette version.
- [x] Une équipe qui héberge sa propre version web peut cacher cette entrée.

## Lot C : administration (`/admin/`)
- [x] Page à part dans le projet `apps/web`, avec les composants de `packages/ui` ; elle ne charge pas le cœur de l'application.
- [x] Connexion par e-mail et mot de passe. Un seul compte, imposé par la base. Ni inscription, ni mot de passe oublié en ligne : le compte se crée et se change par une commande sur le serveur, qui lit le mot de passe sans l'afficher.

### Feedbacks
- [x] Liste avec tri par date, filtres par type, statut, période, version et système, et recherche dans le texte. L'adresse de la page garde les filtres.
- [x] Statuts : nouveau, à traiter, en cours, déjà fait, rejeté, non planifié, non décidé, peut-être, doublon. Un doublon renvoie vers l'original.
- [x] Note interne, historique des changements de statut, action sur plusieurs feedbacks à la fois.
- [x] Suppression définitive avec confirmation ; export en CSV et JSON. Un export CSV ne peut pas déclencher de formule dans un tableur.
- [x] Un feedback s'affiche en texte simple : jamais de HTML, d'image distante ni de lien ouvert sans confirmation.

### Tableau de bord
- [x] Téléchargements : total, par jour, par version, par système et par type de paquet, avec la date et l'heure de chacun.
- [x] Site : pages vues, visiteurs estimés par jour, pages les plus lues, site d'origine, langue, famille de navigateur et de système, clics sur « Ouvrir l'application web ».
- [x] Feedbacks : reçus par semaine, répartition par type et statut.
- [x] Période au choix, comparaison avec la précédente, tableau accessible sous chaque graphique.

## Lot D : mesure du site
- [x] Téléchargements comptés par le serveur : le lien passe par `/api/download/…`, qui note puis redirige vers le fichier. Seuls les fichiers de `versions.json` sont acceptés, donc aucune redirection vers un autre site. Si le serveur est arrêté, la page donne le lien direct.
- [x] Reprises, doublons rapprochés et robots connus sont écartés ; le tableau de bord dit que les chiffres sont des estimations. Les paquets pris ailleurs (GitHub, gestionnaires) ne sont pas comptés.
- [x] Collecté pour une page : date, page, domaine d'origine, langue, familles de navigateur et de système. Ni cookie, ni stockage dans le navigateur, ni empreinte, ni service tiers.
- [x] L'adresse IP n'est jamais enregistrée. Les visiteurs d'un jour sont comptés avec une empreinte salée ; le sel est tiré au hasard, change chaque jour et n'est pas conservé.
- [x] « Do Not Track » et « Global Privacy Control » sont respectés : rien n'est compté.
- [x] Dans `/app/`, rien n'est mesuré : ni requêtes, ni clics, ni erreurs.

## Lot E : sécurité

### Envois publics
- [x] Limites par visiteur et pour tout le serveur, sur chaque route : par exemple 5 feedbacks par heure et 20 par jour. Au-delà, réponse `429` avec le délai d'attente.
- [x] Taille maximale de chaque champ et de chaque demande, délais courts, nombre de connexions limité.
- [x] Contre les robots : champ piège, durée minimale de remplissage, petit calcul demandé au client, refus d'un texte déjà reçu. Pas de captcha tiers.
- [x] Plafond de la base : une avalanche d'envois ne remplit pas le disque.
- [x] L'adresse du visiteur n'est lue dans `X-Forwarded-For` que si la demande vient du serveur web local.

### Connexion
- [x] Mot de passe haché avec Argon2id, 14 caractères au moins. Même réponse et même durée, que l'e-mail existe ou non.
- [x] Après 5 échecs, attente qui double à chaque essai, par adresse et pour tout le serveur. Le compte ne se verrouille pas définitivement : un attaquant ne peut pas en chasser l'administrateur.
- [x] Deuxième facteur par code (TOTP), avec codes de secours ; activé par défaut.
- [x] Session : jeton aléatoire gardé haché, cookie `Secure`, `HttpOnly`, `SameSite=Strict`, limité à `/api/admin`. Fin après 30 minutes sans activité ou 12 heures ; « Déconnecter partout ».
- [x] Jeton contre les demandes forgées et contrôle de `Origin` sur chaque modification ; mot de passe redemandé pour un export ou une suppression en masse.
- [x] Journal des connexions et des actions, visible dans l'administration.

### Pages et serveur
- [x] Politique de sécurité (CSP) stricte propre à `/admin/`, jamais affichée dans un cadre, jamais mise en cache, absente des moteurs de recherche.
- [x] Le service worker de `/app/` ne couvre ni `/admin/` ni `/api/`.
- [x] Requêtes SQL paramétrées seulement ; erreurs publiques sans détail interne.
- [x] Processus lancé par un utilisateur sans droits, avec accès à son seul dossier de données (réglages `systemd`).
- [x] Dépendances contrôlées comme celles du reste du projet.

## Lot F : confidentialité et textes légaux
- [x] `legal/privacy` dit ce qui est collecté, pourquoi, où, combien de temps, et comment faire supprimer ses données ; une partie pour le site, une pour les feedbacks, une pour l'application de bureau.
- [x] `legal/terms` ajoute les règles d'usage du feedback.
- [x] Les phrases devenues fausses sont corrigées en trois langues : « aucune donnée collectée » et « ni serveur à nous » (`legal.md`, `faq.md`, `index.md`, `settings.md`), ainsi que la notice d'entrée du web. « Aucune télémétrie » reste vrai pour l'application et le dit.
- [x] Durées : e-mail effacé 90 jours après la clôture d'un feedback, feedback supprimé après 24 mois, détail des téléchargements et des visites réduit à des totaux par jour après 13 mois. Un nettoyage quotidien les applique.
- [x] Le formulaire renvoie à la page de confidentialité, à côté du bouton « Envoyer ».
- [x] Les plans 75 (connexions permises) et 76 (télémétrie) sont mis à jour : l'envoi d'un feedback rejoint la liste fermée.
- [x] Un test compare les champs réellement enregistrés à la liste publiée : en ajouter un sans mettre la page à jour le fait échouer.

## Lot G : déploiement (préparé, non lancé)
- [x] Le serveur est construit et déployé avec le site et l'application web, par le même workflow (plans 71 et 73), dans une même version.
- [x] Données dans `/var/lib/u-fetch`, hors de `/var/www/u-fetch` : l'envoi du site, qui supprime les anciens fichiers, ne peut pas les toucher.
- [x] Mise à jour : copie de la base, nouveau binaire, contrôle de l'état ; retour automatique à la version précédente s'il échoue.
- [x] Sauvegarde quotidienne chiffrée, avec un essai de restauration documenté.
- [x] Configuration du serveur web fournie : routes, HTTPS, limites, en-têtes.

## Vérifications
- [x] Parcours complet : feedback depuis le bureau et le web, réception, tri, changement de statut, suppression.
- [x] Attaques essayées : rafales, corps énorme, faux `X-Forwarded-For`, connexions en série, HTML et formules dans un feedback, demande forgée, session volée ou expirée, accès à chaque route d'administration sans session.
- [x] Application de bureau : aucune connexion tant que « Envoyer » n'est pas cliqué (test hors ligne existant).
- [x] Une base remplie de 100 000 feedbacks et 1 000 000 de visites s'affiche en moins d'une seconde.
- [x] Clavier, axe-core, clair et sombre, trois langues.

## Décisions
- **Pas de base de données à installer** : SQLite est compilé dans le binaire du serveur. Ni service, ni port, ni compte à gérer : un seul fichier, créé au premier démarrage. De simples fichiers texte éviteraient SQLite, mais il faudrait réécrire le tri, les filtres, les écritures simultanées et la reprise après une coupure.
- **Administration dans `apps/web`** : même construction et mêmes composants, mais page séparée du client.
- **Mesure sur le site seulement** : ni l'application de bureau, ni `ufetch`, ni `ufetch serve` ne comptent quoi que ce soit, même le nombre de lancements ou la version installée.
- **Collecte réduite** : seulement ce que le tableau de bord montre. « Tout ce qui est collectable » exposerait des données personnelles sans utilité, et demanderait un bandeau de consentement.
- **Risque accepté** : `/app/` et `/admin/` partagent la même origine, donc une faille du client web pourrait viser une session d'administration ouverte. Les protections du lot E la limitent ; un sous-domaine séparé pour l'administration l'écarterait.

- **Mesures réduites dès leur arrivée** : une page vue n'est jamais gardée seule, elle ajoute un à des totaux du jour (table `daily`). Seuls les téléchargements ont une date et une heure. Les visiteurs ne sont que des empreintes en mémoire, avec un sel tiré chaque jour ; un redémarrage les recompte.
- **Limites** : 5 feedbacks par heure et 20 par jour par visiteur (un bloc IPv6 `/64` compte pour un), 200 par heure en tout, demandes de 64 Ko au plus. Un téléchargement au-delà de la limite aboutit sans être compté ; repris dans l'heure, il compte une fois.
- **Attente à la connexion** : dès le cinquième échec, 5 secondes puis le double, 15 minutes au plus par adresse et 10 secondes pour tout le serveur. Une adresse déjà connectée n'attend pas à cause des autres.
- **Second facteur** : sa clé dépend de `UF_API_SECRET`. Une base volée seule ne la donne pas ; changer le secret oblige à refaire `admin set`.
- **Journal des actions** : 10 000 lignes et 13 mois au plus. Toute copie de la base, sauvegardes comprises, est supprimée après 30 jours, comme l'annonce la page de confidentialité.
- **Un seul fichier pour les en-têtes** : `deploy/nginx.conf`. Le serveur local des tests les y lit, donc les tests du site, de l'application et de l'administration vérifient ceux qui seront en ligne.
- **`Referrer-Policy: same-origin` sur le site** : avec `no-referrer`, le navigateur annonce `Origin: null` sur les mesures, et le serveur les refuserait.

## Essayé, et ce qui ne l'est pas
- Mise à jour du serveur et retour automatique : rejoués par `apps/docs/scripts/deploy.test.mjs`, avec des commandes du système factices.
- Rien n'a été lancé sur un vrai serveur : ni `nginx -t`, ni les services `systemd`, ni la sauvegarde chiffrée et sa restauration. Le premier déploiement suit [deploy/README.md](../../deploy/README.md), essai de restauration compris.

## À fournir avant la mise en ligne
- Contact du responsable, à publier dans les pages de confidentialité et de conditions : `tsito.herilanto@gmail.com` (donné le 26/12/2026). L'adresse est écrite à un seul endroit du code, reprise par les trois langues.
- Nom du responsable, à publier à côté du contact : orthographe exacte à confirmer.
- E-mail du compte d'administration, jamais écrit dans le dépôt.
- Relecture des textes légaux par une personne compétente.
