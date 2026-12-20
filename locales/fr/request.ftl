## Éditeur de requête (plan 13)
request-loading = Chargement de la requête…
request-missing = Cette requête n’est plus dans la collection.
request-saving = Enregistrement…
request-saved = Enregistré
request-save-error = La requête n’a pas pu être enregistrée.
request-method = Méthode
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
request-auth-placeholder = Les réglages d’authentification arrivent avec le plan 16.
request-docs = Documentation
request-docs-hint = Le Markdown est pris en charge.
request-split-label = Redimensionner le volet de réponse
request-path-hint = Les paramètres écrits `:nom` dans l’URL apparaissent ici.
request-path-empty = Aucun paramètre de chemin. Écrivez `:nom` dans l’URL pour en créer un.
request-headers-implicit = Ajoutés automatiquement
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
request-kv-bulk-hint = Une paire `nom: valeur` par ligne. Les lignes commençant par # sont ignorées.
request-kv-empty = Aucune ligne.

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
request-body-form-empty = Aucun champ.
request-body-field-type = Type
request-body-field-text = Texte
request-body-field-file = Fichier
request-body-content-type = Content-Type (facultatif)
request-body-src = Fichier
request-body-src-placeholder = ./collection/chemin/fichier.bin
request-body-binary-hint = Chemin d’un fichier dans la collection, envoyé tel quel.
request-body-add-field = Ajouter un champ

## Réglages de la requête
request-settings-hint = Un champ vide hérite de la collection, du dossier et de la valeur par défaut.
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
