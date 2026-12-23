## Automatisations (plan 31)
tree-new-automation = Nouvelle automatisation
tree-new-automation-name = Nouvelle automatisation
tab-automation = Automatisation
automation-missing = Cette automatisation n’existe plus.
automation-steps = Étapes
automation-step = Étape
automation-steps-empty = Aucune étape. Glissez ici des requêtes depuis l’arbre, ou utilisez le bouton +.
automation-steps-resize = Redimensionner la liste des étapes
automation-run-resize = Redimensionner le volet d’exécution
automation-add = Ajouter une étape
automation-add-request = Ajouter une requête de la collection
automation-add-http = Ajouter une nouvelle requête HTTP
automation-settings = Entrées et valeurs par défaut
automation-step-actions = Actions de l’étape { $step }
automation-remove = Retirer l’étape
automation-run-from = Lancer depuis cette étape
automation-start = Lancer
automation-start-shortcut = Lancer (Ctrl+Entrée)
automation-step-by-step = Pas à pas
automation-next = Étape suivante
automation-pause = Pause
automation-resume = Reprendre
automation-stop = Arrêter
automation-step-id = Identifiant de l’étape, utilisé dans les références
automation-step-shared = Utilise « { $name } » de la collection
automation-step-changed = Utilise « { $name } » avec des modifications propres à l’étape
automation-step-own = Requête propre à cette automatisation
automation-override-reset = Annuler les modifications
automation-detach = Détacher
automation-detach-hint = Copier la requête dans cette automatisation, pour qu’elle ne suive plus la collection
automation-attach = Ajouter à la collection
automation-attach-hint = Enregistrer cette requête dans la collection et l’utiliser depuis là
automation-tab-extract = Extraire
automation-tab-timing = Temps
automation-tab-errors = Erreurs
automation-extract = Valeurs à extraire
automation-extract-hint = Les étapes suivantes les lisent avec {"{{"}steps.{ $step }.nom{"}}"}.
automation-extract-from = Origine
automation-extract-pattern = Chemin, nom ou motif
automation-extract-default = Par défaut
automation-extract-secret = Secret
automation-extract-save = Vers l’environnement
automation-extract-add = Extraire { $name }
automation-from-body = Body (JSONPath)
automation-from-xpath = Body (XPath)
automation-from-header = En-tête
automation-from-cookie = Cookie
automation-from-status = Statut
automation-from-regex = Expression régulière
automation-from-script = Script
automation-with = Variables de cette étape
automation-with-hint = Elles remplacent celles de la collection et de l’environnement, pour cette étape seulement.
automation-none = Aucun
automation-delay = Délai avant la requête suivante (ms, ou min-max)
automation-delay-before = Attente supplémentaire avant cette étape (ms)
automation-timeout = Durée maximale d’une requête (ms)
automation-connect-timeout = Durée maximale de connexion (ms)
automation-rate-requests = Débit maximal : requêtes
automation-rate-seconds = Débit maximal : par combien de secondes
automation-max-duration = Durée totale maximale (ms)
automation-on-error = Si l’étape échoue
automation-on-error-default = Par défaut ({ $value })
automation-on-error-stop = Arrêter
automation-on-error-continue = Continuer
automation-if = Exécuter seulement si
automation-expect = Statuts attendus
automation-expect-any = Tous
automation-retry = Nouvelles tentatives
automation-retry-max = Nombre maximal
automation-retry-backoff = Attente avant de réessayer (ms)
automation-retry-factor = Multiplier l’attente par
automation-retry-status = Réessayer sur les statuts
automation-retry-timeout = Réessayer après un dépassement de durée
automation-reauth = Reconnexion
automation-reauth-hint = Si le serveur refuse la requête, relancer l’étape de connexion, puis renvoyer la requête une fois.
automation-reauth-step = Étape de connexion
automation-reauth-status = Sur les statuts
automation-inputs = Entrées
automation-inputs-hint = Valeurs demandées avant chaque exécution. Les étapes les lisent avec {"{{"}inputs.nom{"}}"}.
automation-defaults = Valeurs par défaut des étapes
automation-run = Exécution
automation-timeline = Chronologie
automation-response = Réponse
automation-response-hint = Choisissez une valeur pour l’extraire.
automation-response-empty = Lancez l’automatisation, puis choisissez une étape pour voir sa réponse.
automation-run-empty = Pas encore exécutée.
automation-past = Exécutions
automation-past-pick = Choisir une exécution
automation-state = Résultat
automation-status = Statut
automation-duration = Durée
automation-previous = Exécution précédente
automation-values = Valeurs et erreurs
automation-state-passed = Réussie
automation-state-failed = Échouée
automation-state-timeout = Délai dépassé
automation-state-skipped = Ignorée
automation-state-cancelled = Arrêtée
automation-outcome-passed = Terminée en { $duration }
automation-outcome-failed = Échouée après { $duration }
automation-outcome-stopped = Arrêtée après { $duration }
automation-outcome-expired = Durée maximale atteinte après { $duration }
automation-rerun = Reconnexion
automation-attempts = { $count } tentatives
automation-delta = { $value } ms
automation-ms = { $value } ms
automation-seconds = { $value } s
automation-paused = En pause
automation-sending = Envoi…
automation-waiting-delay = Départ dans { $seconds } s
automation-waiting-retry = Nouvelle tentative dans { $seconds } s
automation-waiting-rateLimit = Débit limité : { $seconds } s

## Boucles et groupes (plan 32)
automation-add-group = Ajouter un groupe
automation-group = Groupe
automation-group-count = { $count ->
    [one] Groupe d’une étape
   *[other] Groupe de { $count } étapes
}
automation-group-empty = Groupe vide. Glissez ici des requêtes.
automation-group-enter = Placer dans le groupe précédent
automation-group-leave = Sortir du groupe
automation-tab-loop = Boucle
automation-loop-mode = Répéter
automation-loop-none = Non
automation-loop-forEach = Pour chaque élément d’une liste
automation-loop-times = Un nombre de fois
automation-loop-while = Tant que
automation-loop-until = Jusqu’à
automation-loop-source = Liste
automation-loop-source-expression = Expression
automation-loop-source-list = Valeurs
automation-loop-source-file = Fichier CSV ou JSON
automation-loop-expression = Expression de la liste
automation-loop-list = Valeurs, séparées par des virgules
automation-loop-file = Chemin du fichier dans la collection
automation-loop-as = Nom de l’élément
automation-loop-count = Nombre de fois
automation-loop-condition = Condition
automation-loop-max = Nombre maximal d’itérations
automation-loop-delay = Délai entre deux itérations (ms, ou min-max)
automation-loop-break = Arrêter la boucle si
automation-loop-on-error = Si une itération échoue
automation-loop-on-error-stop = Arrêter la boucle
automation-loop-on-error-skip = Passer à la suivante
automation-loop-on-error-retry = La rejouer une fois
automation-loop-collect = Éléments à cumuler (JSONPath)
automation-loop-collect-hint = Les étapes suivantes lisent les éléments avec {"{{"}steps.{ $step }.collected{"}}"}.
automation-loop-variables = Dans la boucle : { $names }.
automation-iteration = Itération { $index }
automation-iteration-of = Itération { $index } sur { $count }
automation-iterations = { $count ->
    [one] { $count } itération
   *[other] { $count } itérations
}
automation-iterations-failed = { $count } en échec
automation-collected = { $count ->
    [one] { $count } élément
   *[other] { $count } éléments
}
automation-timeline-hidden = { $count } résultats plus anciens ne sont pas affichés.
automation-timeline-more = En afficher plus

## Pagination et fichiers (plan 33)
automation-tab-collect = Pages et fichiers
automation-paginate = Pagination
automation-paginate-page = Numéro de page
automation-paginate-offset = Décalage
automation-paginate-cursor = Curseur
automation-paginate-link-header = Lien de l’en-tête Link
automation-paginate-next-url = Adresse de la page suivante dans la réponse
automation-paginate-param = Paramètre
automation-paginate-start = Première valeur
automation-paginate-step = Pas
automation-paginate-limit = Éléments par page
automation-paginate-limitParam = Paramètre du nombre d’éléments
automation-paginate-next-cursor = Curseur suivant (JSONPath)
automation-paginate-next-next-url = Adresse suivante (JSONPath)
automation-paginate-custom = La suite est lue par un extracteur « { $from } », à modifier dans le fichier.
automation-paginate-stopWhen = Arrêter après une page si
automation-paginate-maxPages = Nombre maximal de pages
automation-paginate-end-page = S’arrête à la première page vide, ou plus courte que le nombre d’éléments par page.
automation-paginate-end-offset = S’arrête à la première page plus courte que le nombre d’éléments par page.
automation-paginate-end-cursor = S’arrête quand la réponse n’a plus de curseur.
automation-paginate-end-link-header = S’arrête quand la réponse n’a plus de lien vers la page suivante.
automation-paginate-end-next-url = S’arrête quand la réponse n’a plus d’adresse suivante.
automation-page = Page { $index }
automation-pages = { $count ->
    [one] { $count } page
   *[other] { $count } pages
}
automation-outputs = Fichiers
automation-outputs-hint = Écrits à la fin de l’automatisation.
automation-outputs-step-hint = Écrits chaque fois que l’étape se termine.
automation-output-add = Ajouter un fichier
automation-output-new = Nouveau fichier
automation-output-remove = Retirer ce fichier
automation-output-from = Contenu
automation-output-file = Fichier, dans la collection ou chemin complet
automation-output-format = Format
automation-output-format-pick = Choisir un format
automation-output-format-json = JSON
automation-output-format-jsonl = JSON Lines
automation-output-format-csv = CSV
automation-output-format-raw = Tel que reçu
automation-output-mode = Si le fichier existe
automation-output-mode-overwrite = Le remplacer
automation-output-mode-append = Écrire à la suite
automation-output-mode-timestamped = En créer un autre, daté
automation-output-columns = Colonnes (toutes si vide)
automation-output-separator = Séparateur
automation-output-tab = Tabulation
automation-output-header = Écrire le nom des colonnes
automation-output-per-page = Un fichier par page
automation-output-secrets = Écrire les valeurs secrètes en clair
automation-output-tracked = Ce fichier serait ajouté au dépôt git.
automation-output-ignore = L’ignorer
automation-output-written = { $count ->
    [one] { $count } élément
   *[other] { $count } éléments
} · { $size } Ko
automation-outputs-hidden = { $count ->
    [one] { $count } autre fichier
   *[other] { $count } autres fichiers
}
automation-resume-page = Reprendre à la page { $page }
automation-resume-hint = L’étape « { $step } » a été interrompue. Les étapes d’avant sont refaites, puis ses fichiers sont complétés.
automation-connection = Connexion
automation-tab-actions = Actions
automation-connection-hint = Une connexion nommée reste ouverte pour les étapes suivantes, qui la reprennent sous le même nom.
automation-actions-hint = Une clé par action : message, send, emit, expect, wait ou close.
automation-actions-invalid = Le JSON est incomplet, ou contient une autre clé que ws, sse, sio, override et actions.
automation-add-session = Connexion temps réel
