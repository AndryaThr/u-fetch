# Administration du site (plan 80)
admin-title = Administration d’u-fetch
admin-email = E-mail
admin-password = Mot de passe
admin-code = Code de votre application d’authentification, ou code de secours
admin-login = Se connecter
admin-logout = Se déconnecter
admin-logout-all = Déconnecter partout
admin-dashboard = Tableau de bord
admin-feedback = Feedbacks
admin-audit = Journal
admin-cancel = Annuler
admin-back = Retour à la liste

# Tableau de bord
admin-period = Période
admin-days = { $count } jours
admin-from = Du
admin-to = Au
admin-date = Date
admin-table = Valeurs en tableau
admin-total-views = Pages vues
admin-total-visitors = Visiteurs de chaque jour, additionnés
admin-total-downloads = Téléchargements
admin-total-openApp = Clics sur « Ouvrir l’application web »
admin-total-feedback = Feedbacks reçus
admin-before = Période précédente : { $count }
admin-estimates = Ces chiffres sont des estimations : robots, reprises de téléchargement et navigateurs qui refusent le suivi sont écartés, et les paquets pris sur GitHub ou par un gestionnaire ne sont pas comptés.
admin-visits = Visites du site
admin-weekly = Feedbacks par semaine
admin-split-feedback-kind = Feedbacks par type
admin-split-feedback-status = Feedbacks par statut
admin-split-page = Pages les plus lues
admin-split-referrer = Site d’origine
admin-split-language = Langues des visiteurs
admin-split-browser = Navigateurs
admin-split-system = Systèmes des visiteurs
admin-split-download-version = Téléchargements par version
admin-split-download-system = Téléchargements par système
admin-split-download-kind = Téléchargements par type de paquet
admin-other = Autre
admin-nothing = Rien sur cette période.
admin-each-download = Chaque téléchargement
admin-file = Fichier
admin-package = Paquet

# Tri des feedbacks
admin-search = Rechercher
admin-all = Tous
admin-reset = Effacer les filtres
admin-kind = Type
admin-status = Statut
admin-version = Version
admin-system = Système
admin-language = Langue
admin-found = { $count ->
    [one] { $count } feedback
   *[other] { $count } feedbacks
}
admin-chosen = { $count } sélectionnés
admin-choose = Sélectionner { $ticket }
admin-choose-all = Sélectionner toute la page
admin-newest-first = Date, plus récents d’abord
admin-oldest-first = Date, plus anciens d’abord
admin-pages = Pages
admin-page = Page { $page } sur { $pages }
admin-previous = Précédente
admin-next = Suivante
admin-export = Exporter en { $format }
admin-export-text = Le fichier contient les { $count } feedbacks de cette liste, e-mails compris.
admin-delete = Supprimer
admin-delete-text = { $count ->
    [one] Ce feedback sera supprimé définitivement.
   *[other] Ces { $count } feedbacks seront supprimés définitivement.
}
admin-status-new = Nouveau
admin-status-todo = À traiter
admin-status-in-progress = En cours
admin-status-done = Déjà fait
admin-status-rejected = Rejeté
admin-status-not-planned = Non planifié
admin-status-undecided = Non décidé
admin-status-maybe = Peut-être
admin-status-duplicate = Doublon
admin-new-status = Nouveau statut
admin-original = Numéro de l’original
admin-duplicates = Doublons
admin-apply = Appliquer
admin-facts = Détails
admin-ticket = Numéro
admin-received = Reçu
admin-closed = Clos
admin-source = Envoyé depuis
admin-source-desktop = Application de bureau
admin-source-web = Application web
admin-source-site = Site
admin-sort = Tri
admin-note = Note interne
admin-save-note = Enregistrer la note
admin-history = Changements de statut

# Journal
admin-action = Action
admin-detail = Détail
admin-action-login = Connexion
admin-action-login-failed = Connexion refusée
admin-action-recovery-code = Code de secours employé
admin-action-logout = Déconnexion
admin-action-logout-all = Déconnexion partout
admin-action-update = Feedbacks modifiés
admin-action-delete = Feedbacks supprimés
admin-action-export = Feedbacks exportés

# Refus du serveur
admin-error-login = E-mail, mot de passe ou code refusé.
admin-error-password = Mot de passe refusé.
admin-error-session = Votre session a pris fin. Reconnectez-vous.
admin-error-too-many = Trop d’essais. Réessayez dans { $seconds } s.
admin-error-original = Ce numéro n’est pas celui d’un original : il est inconnu, lui-même un doublon, ou dans votre sélection.
admin-error-not-found = Ce feedback n’existe plus.
admin-error-offline = Le serveur est injoignable.
admin-error-other = Le serveur a refusé ({ $code }).
admin-original-example = UF-XXXX-XXXX
