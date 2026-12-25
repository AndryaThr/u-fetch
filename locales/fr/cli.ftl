# Aide : mots
cli-help-usage = Utilisation :
cli-help-arguments = Arguments{ "\u00A0" }
cli-help-options = Options{ "\u00A0" }
cli-help-commands = Commandes{ "\u00A0" }
cli-help-command = COMMANDE

# Commandes
cli-command-ufetch = Envoie des requêtes et exécute des collections depuis le terminal.
cli-command-send = Envoie une requête et affiche sa réponse.
cli-command-run = Exécute une collection, un dossier, une requête, une automatisation ou un fichier Postman.
cli-command-import = Importe un fichier ou une adresse dans une collection.
cli-command-export = Exporte une collection, un dossier ou un environnement.
cli-command-convert = Convertit un fichier sans l’ajouter à vos collections.
cli-command-fmt = Réécrit les fichiers d’une collection dans leur forme standard.
cli-command-migrate = Réécrit une collection au format de fichier actuel.
cli-command-configure = Écrit un profil avec les options données.
cli-command-settings = Lit et modifie les paramètres.
cli-command-settings-list = Liste les paramètres appliqués.
cli-command-settings-get = Affiche un paramètre.
cli-command-settings-set = Modifie un paramètre.
cli-command-settings-reset = Revient à la valeur par défaut.
cli-command-settings-edit = Ouvre le fichier de paramètres dans votre éditeur.
cli-command-settings-path = Affiche le chemin du fichier de paramètres.
cli-command-collections = Gère la liste des collections.
cli-command-collections-list = Liste les collections connues.
cli-command-collections-add = Ajoute une collection existante à la liste.
cli-command-collections-new = Crée une collection.
cli-command-collections-clone = Clone un dépôt git et l’ajoute à la liste.
cli-command-collections-remove = Retire une collection de la liste.
cli-command-collections-fav = Ajoute une collection aux favoris.
cli-command-collections-unfav = Retire une collection des favoris.
cli-command-collections-trust = Autorise les scripts d’une collection.
cli-command-collections-untrust = N’autorise plus les scripts d’une collection.
cli-command-collections-tag = Remplace les étiquettes d’une collection.
cli-command-collections-export = Exporte la liste des collections.
cli-command-collections-import = Importe une liste de collections et clone celles qui manquent.
cli-command-secrets = Gère les valeurs secrètes d’une collection.
cli-command-secrets-list = Liste les variables secrètes et indique si elles ont une valeur.
cli-command-secrets-set = Enregistre une valeur secrète, lue sur l’entrée standard.
cli-command-secrets-delete = Supprime une valeur secrète.
cli-command-secrets-edit = Édite les secrets d’équipe d’un environnement dans votre éditeur.
cli-command-secrets-recipients = Gère qui peut lire les secrets d’équipe.
cli-command-secrets-recipients-list = Affiche votre clé publique et les destinataires.
cli-command-secrets-recipients-add = Ajoute un destinataire et chiffre de nouveau les secrets d’équipe.
cli-command-secrets-recipients-remove = Retire un destinataire et chiffre de nouveau les secrets d’équipe.
cli-command-completions = Affiche le script de complétion d’un shell.

# Options communes
cli-option-help = Affiche cette aide.
cli-option-version = Affiche la version.
cli-option-profile = Lit des options dans un profil : un fichier, ou le nom d’un de vos profils. Répétable, le dernier l’emporte.
cli-option-lang = Langue des messages.
cli-option-output-format = Format du résultat : texte, un document JSON, ou un objet JSON par ligne.
cli-option-no-color = Affiche sans couleurs.
cli-option-quiet = Affiche seulement le résultat et les échecs.
cli-option-verbose = Affiche plus de détails.
cli-option-environment = Environnement à utiliser : un nom, un identifiant ou un fichier.
cli-option-globals = Fichier de variables globales.
cli-option-env-var = Donne une variable d’environnement de la requête : nom=valeur. Répétable.
cli-option-env-var-from-env = Donne une variable secrète depuis une variable du système : nom=VARIABLE. Répétable.
cli-option-global-var = Donne une variable globale : nom=valeur. Répétable.
cli-option-timeout-request = Durée maximale d’une requête, en millisecondes.
cli-option-insecure = Ne vérifie pas les certificats TLS.
cli-option-trust = Autorise les scripts pour cette exécution seulement.
cli-option-persist-variables = Enregistre les variables modifiées par les scripts.
cli-option-update-snapshots = Remplace les snapshots au lieu de les comparer.

# send
cli-option-request = Requête à envoyer : identifiant, nom, chemin dans la collection ou fichier.
cli-option-send-collection = Collection de la requête : un dossier ou un nom connu. Par défaut, celle du dossier courant.
cli-option-header = Ajoute ou remplace un en-tête : « Nom: valeur ». Répétable.
cli-option-include = Affiche aussi les en-têtes de la réponse.
cli-option-send-output = Écrit le corps de la réponse dans un fichier.
cli-option-send-duration = Termine une session temps réel après cette durée (500ms, 10s, 2m).
cli-option-send-messages = Termine une session temps réel après ce nombre de messages reçus.

# run
cli-option-target = Collection, dossier ou fichier : un chemin ou un nom connu.
cli-option-iterations = Nombre d’itérations. Par défaut, une par ligne de données.
cli-option-iteration-data = Fichier CSV ou JSON avec les données de chaque itération.
cli-option-delay-request = Pause entre deux requêtes, en millisecondes.
cli-option-bail = S’arrête au premier échec.
cli-option-reporters = Rapports à produire, séparés par des virgules.
cli-option-reporter-json-export = Fichier du rapport JSON.
cli-option-reporter-junit-export = Fichier du rapport JUnit.
cli-option-reporter-html-export = Fichier du rapport HTML.
cli-option-export-environment = Écrit l’environnement après l’exécution dans un fichier Postman, sans valeur secrète.
cli-option-input = Entrée de l’automatisation : nom=valeur. Répétable.
cli-option-input-from-env = Entrée de l’automatisation lue dans une variable du système : nom=VARIABLE. Répétable.
cli-option-from-step = Commence l’automatisation à cette étape.
cli-option-resume = Reprend la dernière exécution interrompue de l’automatisation.
cli-option-run-output = Fichier écrit par l’automatisation, à la place de celui qu’elle définit.

# import, export, convert
cli-option-source = Fichier ou adresse à lire.
cli-option-into = Ajoute le contenu à cette collection ou à ce dossier.
cli-option-directory = Dossier de la collection.
cli-option-strict = Échoue avant d’écrire si un élément ne peut pas être converti exactement.
cli-option-format = Format du résultat.
cli-option-output = Fichier à écrire. Par défaut, le résultat est affiché.
cli-option-convert-output = Fichier ou dossier à écrire.

# fmt, configure
cli-option-check = Ne modifie rien et échoue si un fichier n’est pas dans sa forme standard.
cli-option-file = Profil à écrire, en YAML ou en JSON.
cli-option-command = Commande du profil. Ses options peuvent alors être données ici.
cli-option-from = Part d’un profil existant.
cli-option-default = Écrit votre profil par défaut, appliqué à toutes les commandes.

# settings
cli-option-scope = Vos paramètres, ou ceux de la collection.
cli-option-collection = Collection : un dossier ou un nom connu.
cli-option-key = Nom du paramètre, par exemple requestDefaults.timeoutMs.
cli-option-value = Nouvelle valeur. Les listes et les objets s’écrivent en JSON.

# collections
cli-option-name = Nom de la collection.
cli-option-url = Adresse du dépôt git.
cli-option-delete-files = Supprime aussi les fichiers. Refusé si du travail n’a pas été poussé.
cli-option-tags = Nouvelles étiquettes. Sans aucune, les étiquettes sont retirées.
cli-option-collections-import-file = Liste à importer, telle que l’export l’écrit.
cli-option-collections-import-directory = Dossier où cloner les collections manquantes.

# secrets
cli-option-secrets-set-name = Nom de la variable secrète.
cli-option-secrets-delete-name = Nom de la variable secrète.
cli-option-secrets-list-environment = Nom ou identifiant de l’environnement. Par défaut, tous.
cli-option-secrets-set-environment = Nom ou identifiant de l’environnement. Par défaut, l’environnement actif.
cli-option-secrets-delete-environment = Nom ou identifiant de l’environnement. Par défaut, l’environnement actif.
cli-option-secrets-edit-environment = Environnement dont modifier les secrets d’équipe.
cli-option-from-env = Lit la valeur dans cette variable du système.
cli-option-team = Utilise le fichier chiffré partagé avec l’équipe.
cli-option-secrets-recipients-add-name = Nom de la personne.
cli-option-public-key = Clé publique de la personne, qui commence par age1.
cli-option-shell = Shell à compléter.

# Messages
cli-error = Erreur : { $message }
cli-size-b = { $value } o
cli-size-kb = { $value } ko
cli-size-mb = { $value } Mo
cli-report-written = Rapport écrit : { $file }
cli-output-written =
    { $file } : { $items ->
        [one] { $items } élément
       *[other] { $items } éléments
    } ({ $size })
cli-resume-hint = Relancez la même commande avec --resume pour continuer.
cli-pages =
    { $count ->
        [one] { $count } page
       *[other] { $count } pages
    }
cli-iterations =
    { $count ->
        [one] { $count } itération
       *[other] { $count } itérations
    }
cli-collected =
    { $count ->
        [one] { $count } élément
       *[other] { $count } éléments
    }
cli-request-skipped = Un script a ignoré cette requête.
cli-import-approximations = Convertis avec des différences : { $count }
cli-import-ignored = Non convertis : { $count }
cli-imported =
    { $requests ->
        [one] { $requests } requête importée
       *[other] { $requests } requêtes importées
    } dans { $path }
cli-converted =
    { $requests ->
        [one] { $requests } requête convertie
       *[other] { $requests } requêtes converties
    } dans { $path }
cli-file-written = Fichier écrit : { $file }
cli-export-others = Autres fichiers non affichés : { $files }. Utilisez --output pour les écrire.
cli-secrets-left-out = Valeurs secrètes non écrites : { $count }. Utilisez import pour les enregistrer.
cli-fmt-check = Fichiers à réécrire : { $count }
cli-fmt-done = Fichiers réécrits : { $count }, déjà conformes : { $unchanged }
cli-migrate-done = Fichiers migrés : { $count }, déjà à jour : { $unchanged }
cli-setting-set = { $key } modifié dans { $file }
cli-setting-reset = { $key } retiré de { $file }
cli-settings-reset = Tous les paramètres retirés de { $file }
cli-missing = (dossier introuvable)
cli-collections-empty = Aucune collection pour l’instant. Créez-en une avec ufetch collections new.
cli-collection-added = { $name } ajoutée : { $path }
cli-collection-created = { $name } créée : { $path }
cli-collection-removed = { $name } retirée de la liste. Ses fichiers restent dans { $path }
cli-collection-deleted = { $name } supprimée avec ses fichiers.
cli-collection-trusted = Les scripts de { $name } sont autorisés.
cli-collection-untrusted = Les scripts de { $name } ne sont plus autorisés.
cli-collection-tagged = Étiquettes de { $name } modifiées.
cli-collection-favorite = { $name } est dans les favoris.
cli-collection-not-favorite = { $name } n’est plus dans les favoris.
cli-secret-prompt = Valeur de { $name } (elle sera visible ; terminez par Ctrl+Z puis Entrée, ou Ctrl+D) :
cli-secrets-empty = Aucune variable secrète.
cli-secret-set = Secret { $name } enregistré pour { $environment }.
cli-secret-deleted = Secret { $name } supprimé pour { $environment }.
cli-secret-edited =
    { $count ->
        [0] Aucun secret d’équipe pour { $environment }.
        [one] { $count } secret d’équipe enregistré pour { $environment }.
       *[other] { $count } secrets d’équipe enregistrés pour { $environment }.
    }
cli-public-key = Votre clé publique : { $key }
cli-configured = Profil écrit pour { $command } : { $file }
# scan
cli-command-scan = Détecte les secrets dans des fichiers ou dans l’index git.
cli-option-paths = Fichiers ou dossiers à scanner. Par défaut, le dossier courant.
cli-option-staged = Ne scanner que les fichiers indexés dans git.
cli-scan-clean = Aucun secret trouvé dans { $files } fichiers.
cli-scan-found = { $count } secret(s) trouvé(s) dans { $files } fichiers.

# watch (plan 40)
cli-option-watch = Relance la cible à chaque changement des fichiers surveillés ou à intervalle fixe.
cli-option-watch-path = Dossier ou fichier externe à surveiller en plus de la collection. Répétable.
cli-option-interval = Intervalle de relance du mode watch : 500ms, 10s, 2m…
cli-watch-waiting = Mode watch : Ctrl+C pour arrêter.
cli-watch-stopped = Mode watch arrêté : { $runs } exécutions.
cli-watch-regression = Régression : { $tests }
cli-watch-test-failed = ✗ { $name } — { $error }
cli-option-import-fetch-schemas = Télécharge les schémas que cite le WSDL, sans les lister avant.

# mcp (plan 52)
cli-command-mcp = Laisse des agents IA lister et envoyer les requêtes d’une collection, comme serveur MCP.
cli-option-workspace = Collection à exposer : un dossier ou un nom connu. Répétable. Par défaut, le dossier courant.
cli-option-mode = Ce que les agents peuvent faire. Par défaut, la section « mcp » de ufetch.yaml, sinon execute.
cli-option-http = Écoute sur 127.0.0.1 au lieu de l’entrée et de la sortie standard.
cli-option-port = Port du mode HTTP. 0 en choisit un libre.
cli-mcp-listening =
    Serveur MCP à l’écoute : { $url }
    Jeton (Authorization: Bearer) : { $token }
    Ctrl+C pour arrêter.
cli-command-docs = Génère une documentation d'API HTML statique et autonome.
cli-docs-done = Documentation écrite dans { $path } ({ $requests } requêtes).
cli-command-schedule = Planifie des exécutions de collection, dossier ou automatisation avec le planificateur de l’OS.
cli-command-schedule-add = Ajoute une planification et l’enregistre auprès du système.
cli-command-schedule-list = Liste les planifications enregistrées.
cli-command-schedule-disable = Désactive une planification.
cli-command-schedule-enable = Réactive une planification.
cli-command-schedule-remove = Retire une planification et sa tâche système.
cli-command-schedule-runs = Liste les rapports d’une planification.
cli-option-cron = Expression cron à cinq champs : minute heure jour mois jour-semaine.
cli-option-every = Intervalle : 15m, 1h…
cli-option-id = Identifiant de la planification.
cli-option-report-dir = Dossier où écrire les rapports horodatés.
cli-schedule-added = Planification { $id } créée pour { $target }.
cli-schedule-row = { $id } { $state } { $schedule } { $target }


# Serveur de mock (plan 55)
cli-command-mock = Sert un mock local depuis les exemples, les specs et les règles de mock.
cli-option-mock-collection = Collection à servir : un dossier ou un nom connu.
cli-option-mock-port = Port du serveur de mock. 0 en choisit un libre.
cli-option-mock-host = Interface d'écoute. Par défaut 127.0.0.1 (local seulement).
cli-option-mock-record = API réelle à relayer : chaque réponse est enregistrée comme exemple.
cli-mock-listening = Serveur de mock à l'écoute sur { $url } (port { $port }).
# plugins
cli-command-plugins = Gère les plugins WebAssembly.
cli-command-plugins-list = Liste les plugins installés, leurs accès et leur état.
cli-command-plugins-install = Installe un plugin depuis un dossier ou une archive ZIP.
cli-command-plugins-remove = Désinstalle un plugin et supprime ses données.
cli-command-plugins-enable = Active un plugin partout, ou dans une collection.
cli-command-plugins-disable = Désactive un plugin partout, ou dans une collection.
cli-option-plugins-list-collection = Collection dont montrer l’activation.
cli-option-plugins-install-source = Dossier du plugin, son plugin.yaml, ou une archive ZIP.
cli-option-plugins-install-grant = Accès accordé, tel que le plugin le demande (network:hôte, files:dossier, env:NOM). À répéter.
cli-option-plugins-remove-id = Identifiant du plugin.
cli-option-plugins-enable-id = Identifiant du plugin.
cli-option-plugins-disable-id = Identifiant du plugin.
cli-option-plugins-enable-collection = Collection où l’activer. Par défaut, partout.
cli-option-plugins-disable-collection = Collection où le désactiver. Par défaut, partout.
cli-plugins-empty = Aucun plugin installé.
cli-plugin-asks = { $name } demande ces accès :
cli-plugin-installed = { $name } installé. Pour l’activer partout : ufetch plugins enable { $id }
cli-plugin-removed = Plugin { $id } désinstallé.
cli-plugin-enabled = Plugin { $id } activé.
cli-plugin-disabled = Plugin { $id } désactivé.
cli-plugin-state-everywhere = actif partout
cli-plugin-state-collection = actif dans la collection
cli-plugin-state-off = inactif
# tests de charge
cli-command-load = Lance un test de charge sur une requête, un dossier, une automatisation ou une URL.
cli-option-load-target = Requête, dossier, automatisation, fichier *.load.yaml ou URL. Un rapport JSON est relu sans rien envoyer.
cli-option-load-vus = Utilisateurs virtuels qui travaillent en même temps.
cli-option-load-duration = Durée du test : 30s, 5m, 1h.
cli-option-load-iterations = Nombre de passages complets du scénario, partagés entre les utilisateurs virtuels.
cli-option-load-rate = Requêtes à lancer par seconde, quels que soient les temps de réponse.
cli-option-load-stage = Palier de montée en charge, sous la forme durée:cible (30s:50). À répéter pour enchaîner les paliers. La cible est un nombre d’utilisateurs virtuels, ou un débit avec --rate.
cli-option-load-threads = Threads d’envoi. Par défaut, un par cœur.
cli-option-load-max-error-rate = Part d’échecs acceptée, en pourcentage. 0 par défaut.
cli-option-load-max-p50 = Latence p50 acceptée, en millisecondes.
cli-option-load-max-p90 = Latence p90 acceptée, en millisecondes.
cli-option-load-max-p99 = Latence p99 acceptée, en millisecondes.
cli-option-load-min-rps = Débit minimal accepté, en requêtes par seconde.
cli-option-load-label = Nom de la version mesurée (branche, étiquette…), gardé dans le rapport.
cli-option-load-reporter-json-export = Fichier où écrire le rapport JSON.
cli-option-load-reporter-html-export = Fichier où écrire le rapport HTML.
cli-option-load-compare = Rapport JSON auquel comparer le résultat. Une régression fait échouer la commande.
cli-option-load-tolerance = Écart accepté lors d’une comparaison, en pourcentage.
cli-option-load-export-k6 = Écrit le test sous forme de script k6 dans ce fichier, sans rien envoyer.
cli-load-progress = { $seconds } s — { $requests } requêtes, { $rps }/s, { $errors } échecs, { $active } actifs
cli-load-done = { $seconds } s, { $vus } utilisateurs virtuels, { $iterations } passages, { $size } reçus
cli-load-realtime = { $connections } connexions ouvertes, { $refused } refusées, { $lost } perdues, { $rate } messages reçus par seconde
cli-load-dropped = { $count } départs abandonnés : tous les utilisateurs virtuels étaient pris. Augmentez --vus pour tenir le débit demandé.
cli-load-breach = ✗ { $metric } : { $value } (limite { $limit })
cli-load-regressions = { $count ->
    [0] Aucune régression.
    [one] Une régression.
   *[other] { $count } régressions.
}

# Agent local de la version web (plan 67)
cli-command-serve = Sert l’interface web sur cet ordinateur, avec tout ce que fait l’application de bureau.
cli-option-serve-port = Port de l’agent. 0 en choisit un libre.
cli-option-serve-allow-origin = Autre adresse web autorisée à utiliser l’agent, comme https://fetch.example.com. Répétable.
cli-option-serve-relay = Lance plutôt un relais d’équipe : il ne fait que transmettre des requêtes HTTP, pour les membres qui ont un jeton et vers les hôtes de --allowed-hosts.
cli-option-serve-host = Adresse où le relais écoute.
cli-option-serve-allowed-hosts = Hôte que le relais peut joindre : api.example.com, *.example.com ou hôte:port. Répétable, ou séparés par des virgules.
cli-option-serve-tokens = Fichier des membres de l’équipe, un par ligne : un nom, un espace, un jeton d’au moins 20 caractères.
cli-serve-relay-listening = Relais sur { $url }
cli-serve-relay-token = Donnez à chaque membre le lien { $url }/#relay=<jeton>. Placez un proxy HTTPS devant le relais : les jetons et les requêtes y passent. Ctrl+C arrête le relais.
cli-serve-listening = Ouvrez { $url }
cli-serve-token = Ce lien permet à une page d’agir à votre place, avec vos fichiers et vos secrets : ne le partagez pas. Ctrl+C arrête l’agent.
