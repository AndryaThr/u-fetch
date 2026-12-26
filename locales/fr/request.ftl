## Éditeur de requête (plan 13)
request-loading = Chargement de la requête…
request-missing = Cette requête n’est plus dans la collection.
request-saving = Enregistrement…
request-saved = Enregistré
request-save-error = La requête n’a pas pu être enregistrée.
request-method = Méthode
request-method-choose = Choisir une méthode
request-url = URL
request-url-placeholder = api.exemple.fr/utilisateurs
request-send = Envoyer
request-send-shortcut = Envoyer (Ctrl+Entrée)
request-cancel = Annuler
request-tabs = Sections de la requête
request-tab-params = Paramètres
request-tab-path = Chemin
request-tab-headers = En-têtes
request-tab-body = Corps
request-tab-auth = Auth.
request-tab-settings = Réglages
request-tab-docs = Docs
request-docs = Documentation
request-docs-hint = Le Markdown est pris en charge.
request-split-label = Redimensionner le volet de réponse
request-path-hint = Les paramètres écrits `:nom` dans l’URL apparaissent ici.
request-path-empty = Aucun paramètre de chemin. Écrivez `:nom` dans l’URL pour en créer un.
request-headers-implicit-hint = Ces en-têtes sont calculés par le cœur au moment de l’envoi.
request-header-implicit = En-tête implicite { $name }
request-header-computed = Calculé à l’envoi

## Tableaux clé / valeur
request-kv-enabled-column = Activé
request-kv-name = Nom
request-kv-value = Valeur
request-kv-description = Description
request-kv-remove-column = Retirer
request-kv-enabled = Activer { $name }
request-kv-unnamed = ligne sans nom
request-kv-remove = Retirer la ligne
request-kv-add = Ajouter une ligne
request-kv-bulk = Édition en masse
request-kv-bulk-hint = Une paire `nom: valeur` par ligne. Un # en tête désactive la ligne.
request-kv-empty = Rien pour l’instant.

## Corps
request-body-type = Type de corps
request-body-none = Aucun
request-body-json = JSON
request-body-xml = XML
request-body-text = Texte
request-body-html = HTML
request-body-javascript = JavaScript
request-body-form = Form-data
request-body-urlencoded = URL encodée
request-body-binary = Fichier binaire
request-body-none-hint = Aucun corps n’est envoyé.
request-body-content = Contenu du corps
request-body-field-type = Type
request-body-field-text = Texte
request-body-field-file = Fichier
request-body-content-type = Content-Type (facultatif)
request-body-src = Fichier
request-body-src-placeholder = ./collection/chemin/fichier.bin
request-body-binary-hint = Chemin d’un fichier dans la collection, envoyé tel quel.

## Réglages de la requête
request-settings-hint = Un champ vide hérite de la collection, du dossier et de la valeur par défaut.
request-tls-unverified = Vérification TLS désactivée : le serveur peut être un imposteur.
response-tls-unverified = TLS non vérifié
request-settings-inherit = Hériter
request-settings-yes = Oui
request-settings-no = Non

## SOAP
request-soap-version = Version SOAP
request-soap-action = Action SOAP
request-soap-envelope = Enveloppe SOAP

## Réponse (plan 13, enrichie par le plan 17)
request-response = Réponse
request-response-empty = Envoyez la requête pour voir la réponse.
request-response-sending = Envoi…
request-response-streaming = Réception des événements…
request-response-cancelled = Requête annulée.
request-response-stage-dns = DNS : { $ms }
request-response-stage-connect = TCP : { $ms }
request-response-stage-tls = TLS : { $ms }
request-response-stage-headers = HTTP { $status } { $version }
request-response-progress = Reçu { $down }, envoyé { $up }
request-response-redirects = { $count ->
    [one] { $count } redirection
   *[other] { $count } redirections
}
request-response-loading-body = Chargement du corps…
request-response-body-error = Le corps n’a pas pu être chargé : { $message }
request-response-body-empty = Corps vide.
request-response-truncated = Affichage limité : { $shown } sur { $total }.

## Scripts (plan 26)
request-tab-scripts = Scripts
scripts-pre-request = Pre-request
scripts-post-response = Post-response
scripts-pre-hint = S’exécute avant l’envoi. La requête, les variables et les cookies sont modifiables.
scripts-post-hint = S’exécute après la réponse, avec pm.response et pm.test.
scripts-untrusted = Les scripts sont bloqués tant que cette collection n’a pas été approuvée.
scripts-approve = Approuver les scripts
scripts-dialect = Dialecte des scripts
scripts-convert = Convertir en pm
scripts-converted = Script converti en pm.
scripts-convert-left = À convertir à la main :
scripts-convert-line = ligne { $line } : { $code }
scripts-convert-unread = ligne { $line } : erreur de syntaxe, rien n’a été converti
scripts-blocked = Scripts ignorés : cette collection n’est pas approuvée.
viewer-tab-tests = Tests
viewer-tab-visualizer = Visualisation
viewer-tab-console = Console
viewer-tests-empty = Aucun test n’a été exécuté par les scripts.
viewer-test-pass = RÉUSSI
viewer-test-fail = ÉCHEC
viewer-test-skip = IGNORÉ
viewer-test-line = ligne { $line }
viewer-console-filter = Afficher
viewer-console-filter-all = Tout
viewer-console-filter-log = Journaux
viewer-console-filter-warn = Avertissements
viewer-console-filter-error = Erreurs
viewer-console-filter-network = Réseau
viewer-console-search = Filtrer les messages
viewer-console-empty = Aucun message.
viewer-console-network-ok = { $method } { $url } → HTTP { $code }
viewer-console-network-error = { $method } { $url } — { $error }

## Assertions et snapshots (plan 27)
viewer-json-tree = JSON de la réponse
assertion-menu-label = Générer une assertion
assertion-menu-equal = Égal à
assertion-menu-type = Type
assertion-menu-exists = Existe
assertion-menu-regex = Correspond à une regex
assertion-menu-length = Longueur
assertion-menu-schema = Schéma de la réponse entière
assertion-menu-schema-remove = Ne plus attendre de schéma
snapshot-open = Figer comme référence
snapshot-name = Nom du snapshot
snapshot-ignore = JSONPaths ignorés (séparés par des virgules)
snapshot-ignore-placeholder = $.timestamp, $..id
snapshot-save = Enregistrer le snapshot
snapshot-saved = Snapshot enregistré dans { $path }.
request-kv-add-param = Ajouter un paramètre
request-kv-add-header = Ajouter un en-tête
request-kv-add-field = Ajouter un champ
request-kv-empty-param = Cette requête n’a pas de paramètre.
request-kv-empty-header = Aucun en-tête en plus des automatiques.
request-kv-empty-field = Ce formulaire n’a pas de champ.
request-kv-descriptions = Descriptions
request-kv-move = Glisser pour déplacer, ou Alt+↑ et Alt+↓ dans la ligne
request-kv-move-hint = Alt+Haut et Alt+Bas déplacent la ligne.
request-kv-move-column = Déplacer
request-headers-implicit-count = Ajoutés automatiquement ({ $count })
request-kv-restore = Annuler la suppression
request-send-more = Autres façons d’envoyer
request-send-save = Envoyer et enregistrer dans un fichier
receive-saving = Enregistrement de « { $name } »…
receive-live = Réception en cours…
receive-live-text = Texte reçu jusqu’ici
receive-progress = Avancement
receive-progress-of = { $down } reçus sur { $total }.
receive-only = { $down } reçus.
receive-rate = { $rate }/s
receive-left = encore { $time }
receive-large-title = Ce fichier est gros : la suite n’est pas reçue sans votre accord.
receive-large-hint = Le temps passé ici ne compte pas dans le délai de la requête. Le seuil se règle dans les paramètres des réponses.
receive-file-name = Nom
receive-file-type = Type
receive-file-size = Taille
receive-file-place = Emplacement
receive-size-unknown = Non annoncée par le serveur ({ $received } déjà reçus)
receive-free-space = Place libre dans le navigateur
receive-space-short = Le navigateur n’a pas assez de place pour ce fichier.
receive-save = Enregistrer dans un fichier
receive-anyway = Recevoir quand même
receive-incomplete = Réponse incomplète.
receive-stopped = Arrêtée avant la fin.
receive-timed-out = Le délai de la requête est dépassé.
receive-not-resumable = Le serveur ne permet pas de demander la suite.
receive-restarted = Le serveur n’a pas pu envoyer seulement la suite : tout a été reçu de nouveau depuis le début.
receive-resume = Reprendre
receive-resume-save = Reprendre et enregistrer
receive-timeout-setting = Changer le délai
receive-saved = Enregistrée dans un fichier
receive-file-save = Enregistrer
preview-image-failed = Cette image ne peut pas être affichée.
preview-pdf-failed = Ce PDF ne peut pas être affiché.
preview-pdf-locked = Ce PDF est protégé par un mot de passe : enregistrez-le pour l’ouvrir.
preview-pdf-page = Page { $number }
preview-pdf-pages = PDF, { $count -> 
    [one] { $count } page
   *[other] { $count } pages
 }
