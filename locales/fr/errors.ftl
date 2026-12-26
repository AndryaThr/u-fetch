# Erreurs du cœur : `error-<code>`, le code est stable (CoreError).
error-unknown = Erreur inattendue ({ $code }).
error-io = Impossible d’accéder à « { $path } » : { $message }
error-file-not-utf8 = « { $path } » n’est pas un texte UTF-8.
error-file-unsupported = « { $path } » n’est pas un type de fichier géré par cette version.
error-yaml-empty = Le fichier est vide.
error-yaml-syntax = YAML invalide ligne { $line }, colonne { $column } : { $message }
error-yaml-unsupported = YAML non pris en charge ligne { $line } ({ $feature }) : ancres, alias, tags et documents multiples sont interdits.
error-yaml-duplicate-key = La clé « { $key } » apparaît deux fois (ligne { $line }).
error-format-missing-field = Le champ obligatoire « { $field } » est absent.
error-format-invalid = Le champ « { $field } » est invalide : { $expected } attendu.
error-format-too-new = Ce fichier utilise le format { $found } ; cette version d’u-fetch gère jusqu’au format { $supported }. Il est ouvert en lecture seule.
error-order-invalid = Position invalide dans la liste.
error-command-argument-invalid = Valeur non valide pour « { $name } » : { $reason }
error-window-open-failed = Impossible d’ouvrir une nouvelle fenêtre : { $reason }
error-settings-invalid = Le paramètre « { $path } » ({ $layer }) a une valeur invalide « { $value } » : il est ignoré.
error-settings-scope-forbidden = Le paramètre « { $path } » ne peut pas être défini au niveau { $layer }.
error-settings-scope-readonly = Les paramètres du niveau { $layer } ne sont pas modifiables ici.
error-settings-file-invalid = Le fichier de paramètres « { $path } » est illisible : { $message }
error-settings-watch-failed = Impossible de surveiller le fichier de paramètres : { $reason }
error-theme-extends-cycle = Des schémas de couleurs s’étendent en boucle : { $chain }.
error-theme-not-found = Schéma de couleurs « { $name } » introuvable.
error-collection-not-found = Aucune collection u-fetch dans « { $path } » (ufetch.yaml absent).
error-collection-dir-not-empty = Le dossier « { $path } » existe déjà et n’est pas vide.
error-collection-unknown = Cette collection n’est plus dans la liste.
error-collection-duplicate-id = Cette collection est déjà dans la liste, dans « { $path } ».
error-collection-id-mismatch = Ce dossier contient une autre collection ({ $found }).
error-collection-local-state-tracked = Le .gitignore de cette collection n’ignore pas .ufetch/ : l’état local risque d’aller dans git.
error-collection-in-parent-repo = Cette collection est dans le dépôt git « { $repo } ».
error-git-not-found = Git n’est pas installé ou pas dans le PATH.
error-git-failed = Échec de { $command } : { $message }
error-git-cancelled = Annulé.
error-git-nothing-selected = Aucune ligne sélectionnée.
error-git-partial-unsupported = Ce fichier ne peut pas être indexé partiellement.
error-git-nothing-to-undo = Aucune opération récente à annuler.
error-git-invalid-name = Nom invalide : « { $name } ».
error-git-invalid-url = URL invalide : « { $url } ».
error-git-invalid-path = Chemin invalide : « { $path } ».
error-git-rebase-unknown-commit = Le commit « { $commit } » n’est pas dans la plage de rebase.
error-git-rebase-duplicate-commit = Le commit « { $commit } » apparaît deux fois dans le plan de rebase.
error-git-rebase-incomplete = Le plan de rebase doit lister chaque commit de la plage une fois.
error-git-rebase-squash-first = Le premier commit du plan ne peut pas être fusionné (squash ou fixup).
error-git-rebase-empty-message = Le nouveau message du commit « { $commit } » est vide.
error-git-rebase-in-progress = Une autre opération git est déjà en cours.
error-open-failed = Impossible d’ouvrir le lien : { $message }
error-db-failed = La base locale a renvoyé une erreur : { $reason }
error-db-too-new = La base locale vient d’une version plus récente d’u-fetch (schéma { $found }, géré { $supported }).
error-item-unknown = « { $path } » n’est plus dans la collection.
error-item-parent-invalid = « { $path } » ne peut pas contenir d’autres éléments.
error-item-move-invalid = « { $path } » ne peut pas être déplacé ici.
error-http-timeout =
    { $received ->
        [0] La requête a expiré.
        [one] La requête a expiré. { $received } octet avait été reçu.
        [many] La requête a expiré. { $received } octets avaient été reçus.
        [other] La requête a expiré. { $received } octets avaient été reçus.
       *[none] La requête a expiré.
    }
error-http-dns = Impossible de résoudre le nom d’hôte.
error-http-connect = Impossible de se connecter au serveur.
error-http-tls = La connexion TLS a échoué.
error-tls-expired = Le certificat du serveur a expiré.
error-tls-self-signed = Le certificat du serveur est autosigné ou vient d’une autorité non approuvée. Ajoutez son autorité dans Paramètres > Autorités de certification.
error-tls-unknown-ca = L’autorité qui a signé le certificat du serveur est inconnue. Ajoutez-la dans Paramètres > Autorités de certification.
error-tls-hostname = Le certificat du serveur ne correspond pas au nom d’hôte demandé.
error-tls-client-cert = Le serveur a refusé la connexion faute de certificat client valide.
error-tls-client-cert-invalid = Impossible d’utiliser le certificat client : { $message }
error-tls-client-key-legacy = La clé privée du certificat client utilise un ancien chiffrement PEM. Convertissez-la avec « openssl pkcs8 -topk8 ».
error-tls-ca-file = Impossible de lire l’autorité de certification « { $path } » : { $message }
error-network-secret-missing = Le secret « { $name } », demandé par le certificat client ou le proxy, n’a pas de valeur.
error-http-cancelled = La requête a été annulée.
error-http-failed = La requête HTTP a échoué : { $message }
error-http-too-many-redirects = Trop de redirections.
error-http-body-write = Impossible d’enregistrer le corps de la réponse : { $message }
error-http-body-file = Impossible de lire le fichier « { $path } » : { $message }
error-http-body-outside = Le fichier « { $path } » doit se trouver dans la collection.
error-http-url-missing = L’URL de la requête est vide.
error-http3-unsupported = HTTP/3 ne sait pas faire ceci : { $feature }. Choisissez une autre version de HTTP pour cette requête.
error-vars-cycle = Cycle de variables : « { $name } » se référence elle-même en boucle (profondeur maximale atteinte).
error-vars-override-invalid = Surcharge invalide « { $value } » : format nom=valeur attendu.
error-secret-missing = Le secret « { $name } » n’a pas de valeur pour l’environnement « { $environment } ».
error-secret-store-unavailable = Le trousseau de l’OS est indisponible ; utilisez UFETCH_VAR_* à la place.
error-secret-store-failed = Le trousseau de l’OS a échoué : { $message }
error-environment-unknown = Environnement inconnu (id « { $id } »).
error-environment-file-invalid = Ce fichier n’est pas un environnement : { $path }.
error-vars-scope-unknown = Portée de variables inconnue « { $scope } ».
error-secret-identity-invalid = Identité age invalide : { $message }
error-secret-recipient-invalid = Clé publique age invalide : { $key }
error-secret-team-encrypt = Impossible de chiffrer les secrets d’équipe : { $message }
error-secret-team-decrypt = Impossible de déchiffrer les secrets d’équipe : { $message }
error-secret-team-invalid = Fichier de secrets d’équipe invalide : { $message }
error-secret-team-no-recipient = Aucun destinataire de secret d’équipe n’est configuré (voir ufetch.yaml > recipients).
error-response-not-json = Le body de réponse n’est pas du JSON valide : { $message }
error-response-jsonpath-invalid = Expression JSONPath invalide : { $message }
error-response-table-not-array = JSONPath ne sélectionne pas un tableau d’objets.
error-response-expired = Cette réponse n’est plus disponible.
error-history-failed = Erreur d’historique ({ $context }) : { $message }
error-history-unknown = Cette entrée d’historique n’existe plus.
error-history-replay-mode = Mode de rejeu non pris en charge : { $mode }
error-cookie-invalid = Cookie invalide : { $message }
error-cookie-store-failed = Impossible d’enregistrer les cookies : { $message }
error-codegen-unknown = Générateur de code inconnu : { $generator }
error-history-no-source = La requête d’origine de cette entrée n’est plus dans la collection.
error-graphql-invalid = Variables GraphQL invalides : { $message }
error-graphql-not-graphql = Cette requête n’est pas une requête GraphQL.
error-graphql-introspection-invalid = La réponse d’introspection n’est pas un schéma GraphQL : { $message }
error-graphql-introspection-failed = Échec de l’introspection : { $message }
error-graphql-schema-path = Le fichier de schéma « { $path } » doit être dans la collection.
error-graphql-schema-read = Impossible de lire le schéma « { $path } » : { $message }
error-import-invalid = Impossible de lire ce fichier { $format } : { $message }
error-import-unknown-format = Format non reconnu pour « { $name } » (pris en charge : Postman, Insomnia, Bruno, Hoppscotch, Thunder Client, HTTPie, .http, OpenAPI, Swagger, WSDL, SoapUI, .proto, HAR, cURL, schéma GraphQL, RAML 1.0, Paw en JSON).
error-import-download-status = Le téléchargement de { $url } a échoué (statut { $status }).
error-import-nothing-pending = Rien à importer : affichez d’abord un aperçu.
error-import-several = Ce fichier contient { $count } collections, et une seule est attendue ici. Importez-le plutôt.
error-import-too-large = { $name } est trop volumineux pour être importé.
error-export-unknown-format = Format d’export inconnu : { $format }.
error-export-file-exists = { $path } existe déjà. Choisissez un autre dossier.
error-script-skipped = La requête a été ignorée par un script pre-request.
error-assertion-kind-unknown = Type d’assertion inconnu : { $kind }.
error-snapshot-invalid = Fichier de snapshot invalide : { $path }.
error-run-data-format = Format de données non géré : { $format } (csv ou json attendu).
error-run-data-invalid = Le fichier de données n’a pas pu être lu : { $message }.
error-run-plan-empty = Sélectionnez au moins une requête à exécuter.
error-run-report-format = Format de rapport inconnu : { $format }.
error-run-report-failed = Le rapport n’a pas pu être produit : { $message }.
error-run-unknown = Exécution inconnue : { $id }.

## Authentifications avancées (plan 28)
error-auth-config-missing = Authentification : le champ « { $field } » est vide.
error-auth-hawk-algorithm = Algorithme Hawk non pris en charge : { $algorithm } (sha256 attendu).
error-auth-jwt-algorithm = Algorithme JWT non pris en charge : { $algorithm }.
error-auth-jwt-key = La clé du JWT est illisible : { $message }
error-auth-jwt-payload = Le contenu du JWT doit être un objet JSON : { $message }
error-auth-jwt-sign = Le JWT n’a pas pu être signé : { $message }
error-auth-oauth1 = La signature OAuth 1 a échoué.
error-auth-oauth1-key = La clé privée OAuth 1 est illisible.
error-auth-oauth1-method = Méthode de signature OAuth 1 non prise en charge.
error-auth-oauth1-rsa = La signature RSA OAuth 1 a échoué.
error-auth-oauth2-grant = Flux OAuth 2 non pris en charge : { $grant }.
error-auth-oauth2-token = La réponse du serveur ne contient pas de jeton : { $message }
error-auth-oauth2-refused = Le serveur a refusé la demande ({ $reason }). { $message }
error-auth-random = Le système n’a pas pu produire de données aléatoires.
error-auth-time = L’horloge du système donne une date invalide.
error-auth-url-invalid = Adresse invalide : { $message }
error-oauth-token-crypto = Le jeton enregistré ne peut pas être déchiffré. Obtenez-en un nouveau.
error-oauth-token-key = La clé qui protège les jetons est illisible dans le trousseau du système.
error-oauth-token-needed = Cette requête a besoin d’un jeton OAuth 2. Obtenez-en un depuis son onglet Auth.
error-oauth-token-status = Le serveur de jetons a répondu avec le statut { $status }.
error-oauth-token-fixed = Cette requête n’est pas configurée pour obtenir un jeton OAuth 2.
error-oauth-token-orphan = La configuration qui a obtenu ce jeton a changé ou n’existe plus. Vous pouvez seulement l’oublier.
error-oauth-browser = Le navigateur n’a pas pu être ouvert : { $message }
error-oauth-cancelled = Connexion annulée.
error-oauth-timeout = La connexion a pris trop de temps. Réessayez.
error-oauth-redirect-state = La réponse ne correspond pas à cette connexion. Réessayez.
error-oauth-redirect-port = Le port de redirection n’est pas disponible : { $message }
error-oauth-redirect-local = L’URI de redirection doit désigner cet ordinateur, par exemple http://127.0.0.1:8080/callback : { $uri }
error-oauth-url-scheme = L’adresse « { $field } » doit commencer par http ou https ({ $scheme } trouvé).
error-oauth-revoke-failed = Le serveur n’a pas révoqué le jeton (statut { $status }).

## Automatisations (plan 31)
error-automation-request-missing = L’étape « { $step } » désigne une requête qui n’existe plus.
error-automation-scripts-blocked = Cette requête a des scripts, mais la collection n’est pas approuvée. Approuvez-la pour les autoriser.
error-automation-script-failed = Un script a échoué : { $message }
error-automation-save-secret = « { $name } » est une valeur secrète. Marquez cette variable comme secrète dans { $environment } pour l’enregistrer.
error-automation-save-no-environment = « { $name } » ne peut pas être enregistré : aucun environnement n’est actif.
error-automation-running = Cette automatisation est déjà en cours.
error-automation-expression-invalid = Cette expression n’est pas valide : { $expression } (caractère { $position }).
error-automation-extractor-incomplete = Étape « { $step } » : l’extracteur a besoin du champ « { $field } ».
error-automation-regex-invalid = Cette expression régulière n’est pas valide : { $pattern }
error-automation-xpath-invalid = Ce XPath n’est pas valide : { $path }
error-automation-response-not-xml = La réponse n’est pas du XML valide.
error-automation-empty = Cette automatisation n’a aucune étape. Ajoutez-en une pour l’exécuter.
error-automation-step-id-invalid = « { $step } » n’est pas un identifiant d’étape valide. Utilisez des lettres, des chiffres, « _ » et « - ».
error-automation-step-duplicate = Deux étapes ont l’identifiant « { $step } ».
error-automation-step-form = L’étape « { $step } » doit avoir soit une requête référencée, soit sa propre requête, soit un groupe d’étapes, des branches conditionnelles ou des branches parallèles.
error-automation-branch-form = La « branch » de l’étape « { $step } » attend, pour chaque branche, soit un seul « when », soit un « else: true » final.
error-automation-branch-empty = Une branche de l’étape « { $step } » n’a aucune étape. Ajoutez-en une.
error-automation-parallel-empty = L’étape parallèle « { $step } » n’a aucune branche. Ajoutez-en une.
error-automation-parallel-branch-empty = Une branche de l’étape parallèle « { $step } » n’a aucune étape. Ajoutez-en une.
error-automation-flow-field = « { $field } » ne s’applique pas à l’étape branchée « { $step } ». Réglez-le sur ses étapes.
error-automation-join-orphan = « join » ne s’applique qu’à une étape à branches parallèles ({ $step }).
error-automation-loop-concurrency = La « concurrency » de « { $step } » attend une boucle sur une liste ou un nombre de fois, sans « breakWhen » ni « until », et au moins 1.
error-automation-override-orphan = L’étape « { $step } » modifie une requête sans en référencer une.
error-automation-extract-name = Étape « { $step } » : « { $name } » ne peut pas servir de nom de sortie.
error-automation-reauth-step = L’étape « { $step } » doit se reconnecter avec une étape précédente, sans boucle, pas « { $rerun } ».
error-automation-reference-unknown = L’étape « { $step } » utilise « { $name } », qui n’existe pas.
error-automation-reference-later = L’étape « { $step } » utilise « { $name } », qui vient d’une étape suivante.
error-automation-value-missing = « { $name } » n’a pas encore de valeur. Exécutez l’étape qui la produit.
error-automation-step-unknown = L’étape « { $step } » n’existe pas.
error-automation-input-missing = L’entrée « { $name } » a besoin d’une valeur.
error-automation-reauth-failed = La reconnexion a échoué.
error-automation-status-refused = Le serveur a répondu avec le statut { $status }.
error-automation-extract-missing = La réponse ne contient pas « { $name } ».
error-automation-group-empty = Le groupe « { $step } » n’a aucune étape. Ajoutez-en une.
error-automation-group-field = « { $field } » ne s’applique pas au groupe « { $step } ». Réglez-le sur ses étapes.
error-automation-loop-form = La boucle de « { $step } » doit avoir un seul type : sur une liste, un nombre de fois, tant que ou jusqu’à.
error-automation-loop-unbounded = La boucle de « { $step } » a besoin d’un nombre maximal d’itérations.
error-automation-loop-name = Étape « { $step } » : « { $name } » ne peut pas nommer l’élément d’une boucle.
error-automation-loop-list = La boucle attend une liste : un tableau, ou des valeurs séparées par des virgules, sans variable.
error-automation-loop-file = « { $file } » doit être un fichier .csv ou .json.
error-automation-loop-file-outside = « { $file } » est en dehors de la collection. Placez ce fichier dans son dossier.
error-automation-loop-file-missing = Le fichier « { $file } » est introuvable dans la collection.
error-automation-loop-file-array = « { $file } » doit contenir un tableau JSON.
error-automation-loop-file-invalid = « { $file } » ne peut pas être lu : { $message }
error-automation-loop-exhausted = La boucle de « { $step } » a atteint son maximum de { $max } itérations sans remplir sa condition.
error-automation-pagination-field = La pagination de « { $step } » a besoin du champ « { $field } ».
error-automation-pagination-unbounded = La pagination de « { $step } » pourrait ne jamais s’arrêter. Donnez un nombre maximal de pages, une condition d’arrêt, ou le nombre d’éléments par page avec les éléments à cumuler.
error-automation-pagination-stuck = Le serveur renvoie toujours la même page suivante à « { $step } ».
error-automation-pagination-url = L’adresse de la page suivante n’est pas valide : { $url }
error-automation-pagination-origin = La page suivante est sur un autre serveur ({ $url }). Elle n’a pas été demandée, pour ne pas lui envoyer l’authentification.
error-automation-output-from = Le contenu du fichier « { $file } » n’existe pas. Utilisez les éléments cumulés, le body ou une valeur extraite d’une étape.
error-automation-output-file = « { $file } » n’est pas un nom de fichier valide.
error-automation-output-format = Choisissez le format du fichier « { $file } ».
error-automation-output-separator = Le séparateur du fichier « { $file } » doit être un seul caractère.
error-automation-output-append = Un fichier JSON ne peut pas être complété. Utilisez JSON Lines pour « { $file } ».
error-automation-output-per-page = « { $file } » ne peut être écrit page par page que pour une étape paginée.
error-automation-output-duplicate = Le fichier « { $file } » est écrit deux fois.
error-automation-output-incomplete = L’étape « { $step } » n’est pas allée au bout : ce fichier n’a pas été écrit.
error-automation-output-outside = « { $file } » est en dehors de la collection. Approuvez la collection pour y écrire.
error-automation-output-protected = « { $file } » est dans un dossier protégé.
error-automation-output-write = Impossible d’écrire « { $file } » : { $message }
error-automation-output-secret = « { $name } » est une valeur secrète et ne peut pas servir de nom de fichier.
error-automation-resume-lost = Le début du fichier « { $file } » a disparu. Relancez l’automatisation depuis le début.
error-automation-resume-changed = L’automatisation, ses entrées ou l’environnement ont changé depuis l’interruption. Relancez-la depuis le début.
error-automation-resume-none = Cette exécution ne pourra pas être reprise.

# CLI
error-cli-profile-invalid = Le profil { $file } ne peut pas être lu : { $message }
error-cli-profile-command =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    } : la commande « { $value } » n’existe pas.
error-cli-profile-other-command =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    } : ce profil est prévu pour { $command }, pas pour { $wanted }.
error-cli-profile-key-elsewhere =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    } : « { $key } » est une option de { $command }, pas de { $wanted }.
error-cli-profile-key-unknown =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    } : option inconnue « { $key } ».{ $suggestion ->
        [none] { "" }
       *[other] { " " }Vouliez-vous dire « { $suggestion } » ?
    }
error-cli-profile-type =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    } : « { $key } » doit être { $expected ->
        [boolean] true ou false
        [object] un objet : nom: valeur
        [list] une liste
       *[other] un texte
    }.
error-cli-profile-value =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    } : valeur invalide pour « { $key } » : { $value }.{ $allowed ->
        [none] { "" }
       *[other] { " " }Valeurs possibles : { $allowed }.
    }
error-cli-profile-secret =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    } : « { $key } » semble contenir un secret. Un profil ne doit pas en contenir : utilisez env-var-from-env ou une variable secrète.
error-cli-option-unknown =
    Option inconnue { $option }.{ $suggestion ->
        [none] { "" }
       *[other] { " " }Vouliez-vous dire « { $suggestion } » ?
    }
error-cli-value-invalid =
    Valeur invalide pour { $option } : « { $value } ».{ $allowed ->
        [none] { "" }
       *[other] { " " }Valeurs possibles : { $allowed }.
    }
error-cli-argument-missing = Il manque : { $option }.
error-cli-option-conflict = { $option } ne peut pas être utilisé avec { $other }.
error-cli-command-unknown =
    Commande inconnue « { $command } ».{ $suggestion ->
        [none] { "" }
       *[other] { " " }Vouliez-vous dire « { $suggestion } » ?
    }
error-cli-command-missing = Indiquez une commande. Utilisez --help pour les voir.
error-cli-usage = La commande ne peut pas être lue : { $message }
error-cli-configure-command = Indiquez la commande du profil avec --command.
error-cli-collection-ambiguous = Plusieurs collections se nomment « { $name } ». Utilisez le chemin du dossier.
error-cli-not-a-collection = { $path } n’est pas dans une collection.
error-cli-target-unknown =
    « { $target } » n’est ni un fichier ni une collection connue.{ $suggestion ->
        [none] { "" }
       *[other] { " " }Vouliez-vous dire « { $suggestion } » ?
    }
error-cli-variable-missing = La variable du système { $name } n’est pas définie.
error-cli-nothing-to-run = Il n’y a aucune requête à exécuter dans { $target }.
error-cli-automation-only = { $option } ne sert qu’aux automatisations.
error-cli-requests-only = { $option } ne peut pas servir avec une automatisation.
error-cli-output-none = Cette automatisation n’écrit aucun fichier : --output n’a rien à remplacer.
error-cli-request-unknown =
    Requête « { $request } » introuvable dans la collection.{ $suggestion ->
        [none] { "" }
       *[other] { " " }Vouliez-vous dire « { $suggestion } » ?
    }
error-cli-request-ambiguous = Plusieurs requêtes se nomment « { $name } » : { $first }, { $second }… Utilisez un de ces chemins.
error-cli-convert-strict = Rien n’a été écrit : { $count } différences avec l’original.
error-cli-convert-same = Cette collection est déjà au format u-fetch.
error-cli-export-environment = Un environnement ne s’exporte seul que pour Postman, pas pour { $format }. Exportez la collection entière.
error-cli-setting-unknown =
    Paramètre inconnu « { $key } ».{ $suggestion ->
        [none] { "" }
       *[other] { " " }Vouliez-vous dire « { $suggestion } » ?
    }
error-cli-editor-failed = L’éditeur { $editor } n’a pas pu être utilisé : { $message }
error-cli-collection-unpushed = { $name } contient du travail non poussé. Poussez-le, ou supprimez le dossier vous-même : { $path }
error-cli-environment-missing = Aucun environnement n’est actif. Choisissez-en un avec --environment.
error-cli-secret-empty = La valeur de { $name } est vide.
error-cli-secret-undeclared = { $name } n’est pas une variable secrète de { $file }. Déclarez-la dans ce fichier avec secret: true.
error-merge-not-conflicted = « { $path } » n’est plus en conflit.
error-merge-unresolved = Conflit encore à résoudre : { $path }
error-merge-markers = « { $path } » contient encore des marqueurs de conflit (<<<<<<< et >>>>>>>).
error-merge-driver-not-found = La commande ufetch est introuvable, à côté de l’application comme dans le PATH.
error-version-not-found = « { $path } » n’existe pas dans cette version.
error-replace-regex-invalid = Expression régulière invalide : { $message }
error-replace-stale = Ce fichier a changé depuis l’aperçu : { $path }. Relancez l’aperçu.
error-replace-plan-unknown = Cet aperçu de remplacement n’est plus valide. Relancez l’aperçu.
error-replace-nothing-pending = Aucun remplacement à annuler.
error-theme-builtin-readonly = Le schéma de couleurs intégré « { $name } » ne peut être modifié ni supprimé.
error-theme-invalid-id = Identifiant de schéma de couleurs invalide « { $name } » (lettres, chiffres, - et _ seulement).
error-theme-vscode-invalid = Impossible de lire le thème VS Code : { $message }.
error-themes-watch-failed = Impossible de surveiller le dossier des thèmes : { $reason }.

## Comparaison de réponses et matrice (plan 39)
error-response-diff-xml = XML invalide pour la comparaison : { $message }
error-response-diff-xml-dtd = Une DTD n’est pas acceptée pour comparer des réponses XML.
error-response-diff-xml-entity = Entité XML inconnue : { $name }.
error-response-diff-ignore = Expression JSONPath à ignorer invalide : { $expression } ({ $message }).
error-response-diff-no-body = Le body de cette entrée d’historique n’a pas été enregistré.
error-matrix-no-environment = Sélectionnez au moins un environnement.
error-git-secret-scan = Commit bloqué : { $count } secret(s) potentiel(s) détecté(s). Vérifiez-les ou ajoutez-les à l’allowlist.
error-secret-scan-stale = Le fichier a changé depuis le scan. Relancez le scan.
error-secret-scan-fingerprint-invalid = Empreinte invalide : SHA-256 hexadécimal attendu.
error-secret-scan-convert-failed = Le fichier ne serait plus valide après la conversion.
error-secret-scan-path-invalid = Le chemin est hors de la collection.

# watch (plan 40)
error-watch-no-triggers = Le mode watch n’a aucun déclencheur : surveillez la collection, un chemin ou choisissez un intervalle.
error-watch-interval-zero = L’intervalle du mode watch doit être strictement positif.
error-watch-target-unknown = Cible du mode watch introuvable : { $target }.
error-watch-target-kind = { $target } n’est pas une cible de type { $kind }.
error-watch-path-missing = Le chemin à surveiller n’existe pas : { $path }.
error-watch-failed = Impossible de surveiller les fichiers : { $reason }
error-cli-watch-option = { $option } n’est pas pris en charge avec --watch.
error-cli-watch-required = --watch-path et --interval demandent --watch.

# temps réel (plans 41 à 44)
error-realtime-protocol = Le serveur a envoyé un contenu contraire au protocole : { $message }
error-realtime-lost = La connexion a été coupée : { $message }
error-realtime-refused = Le serveur a refusé la connexion (statut { $status }).
error-realtime-auth-unsupported = Cette authentification n’est pas disponible pour ce protocole.
error-realtime-not-open = La connexion n’est pas ouverte.
error-realtime-timeout = Rien d’attendu n’est arrivé à temps.
error-realtime-too-large = Un message dépasse la limite de { $limit } octets.
error-realtime-message-unsupported = Cette connexion ne peut pas envoyer ce type de message.
error-realtime-binary-invalid = Le contenu binaire n’est pas du base64 ou de l’hexadécimal valide.
error-request-cancelled = La requête a été annulée.
error-sse-not-a-stream = La réponse n’est pas un flux d’événements (text/event-stream).
error-sio-refused = Le serveur a refusé le namespace { $namespace } : { $message }
error-url-invalid = URL invalide : { $url }
error-proxy-unsupported = Ce proxy n’est pas pris en charge pour ce protocole : { $url }
error-proxy-refused = Le proxy a refusé la connexion (statut { $status }).
error-realtime-message-unknown = Cette requête n’a pas de message nommé « { $name } ».
error-sio-version = La version { $version } de Socket.IO n’est pas prise en charge.
error-realtime-session-unknown = Cette session archivée n’existe plus.
error-export-format-unknown = Format d’export inconnu : { $format }.
error-realtime-replay-incomplete = Cette session ne peut pas être rejouée : une partie de ses messages est masquée ou n’a pas été gardée.
error-automation-action-form = Une action d’étape a une seule clé parmi message, send, emit, expect, wait et close, et seulement sur une connexion temps réel (étape { $step }).
error-automation-connection-missing = Étape { $step } : aucune connexion ouverte ne s’appelle « { $name } ».
error-realtime-reply-unexpected = La réponse ne correspond pas à ce qui était attendu.
error-graphql-ws-refused = Le serveur a refusé la connexion des subscriptions (code { $code }) : { $reason }
error-graphql-ws-no-ack = Le serveur n’a pas accepté la connexion en 10 secondes (aucun connection_ack).
error-graphql-schema-missing = La validation des réponses demande un fichier de schéma (schema).
error-automation-pagination-relay = Étape { $step } : la pagination relay demande une requête GraphQL.
error-codegen-graphql-ws = La génération de code n’existe pas pour une subscription GraphQL par WebSocket.
error-xml-invalid = Le XML ne se lit pas, ligne { $line }, colonne { $column } : { $message }
error-xml-too-large = Le document XML dépasse { $max } octets.
error-xml-too-deep = Le document XML a plus de { $max } niveaux imbriqués.
error-xml-dtd-forbidden = Les DTD sont refusées : elles peuvent lire des fichiers et épuiser la mémoire.
error-xml-entity-unknown = Entité XML inconnue : { $name }.
error-soap-wsdl-missing = Le WSDL { $path } est introuvable dans la collection.
error-soap-wsdl-invalid = { $path } n’est pas un WSDL.
error-soap-operation-missing = Le WSDL n’a pas d’opération « { $name } » pour ce service et ce port.
error-soap-operation-none = Choisissez d’abord un WSDL et une opération.
error-soap-attachment-too-large = La pièce jointe { $path } est trop volumineuse pour être envoyée (64 Mo au plus).
error-soap-envelope-invalid = Ce texte n’est pas une enveloppe SOAP : les en-têtes de sécurité et d’adressage ne peuvent pas y être ajoutés.
error-soap-security-material = Le fichier WS-Security { $path } est illisible : { $message }.
error-soap-security-key-invalid = La clé privée WS-Security n’est pas une clé RSA PEM valide : { $message }.
error-soap-security-certificate-invalid = Le certificat X.509 WS-Security est invalide : { $message }.
error-soap-security-sign = La signature XML-DSig n’a pas pu être produite : { $message }.
error-soap-security-verify = La signature XML-DSig ou son condensat est invalide : { $message }.
error-soap-security-encrypt = Le chiffrement XML-Enc n’a pas pu être produit : { $message }.
error-soap-security-decrypt = Le déchiffrement XML-Enc a échoué : { $message }.
error-soap-security-saml-sign-key = Pour signer l’assertion SAML, ajoutez un bloc signature avec une clé privée et un certificat.
error-soap-not-envelope = Une enveloppe SOAP de la version choisie est attendue ici.
error-soap-body-missing = L’enveloppe n’a pas de Body.
error-soap-element-missing = « { $expected } » manque.
error-soap-element-order = « { $expected } » est attendu avant cet élément.
error-soap-element-unexpected = Cet élément n’est pas admis ici.
error-soap-element-unknown = Le schéma ne définit pas cet élément.
error-soap-nil = Cet élément ne peut pas être nil, ou doit alors être vide.
error-soap-text-unexpected = Aucun texte n’est admis ici.
error-soap-type-abstract = Ce type est abstrait : choisissez une de ses variantes avec xsi:type.
error-soap-attribute-missing = L’attribut « { $name } » manque.
error-soap-attribute-unknown = Le schéma ne définit pas l’attribut « { $name } ».
error-soap-value-type = « { $value } » n’est pas un { $type } valide.
error-soap-value-enumeration = « { $value } » n’est pas parmi : { $expected }.
error-soap-value-pattern = « { $value } » ne correspond pas à { $expected }.
error-soap-value-length = « { $value } » n’a pas la longueur attendue ({ $expected }).
error-soap-value-range = « { $value } » est hors des bornes ({ $expected }).
error-soap-value-digits = « { $value } » a trop de chiffres ({ $expected }).
error-automation-pagination-soap = Étape { $step } : une requête SOAP se pagine par page, offset ou curseur.
error-automation-pagination-element = Étape { $step } : l’enveloppe n’a pas d’élément « { $name } » pour recevoir la page.
error-import-soapui-encrypted = Ce projet SoapUI est chiffré. Enregistrez-le sans mot de passe, puis importez-le à nouveau.
error-soap-not-soap = Ce fichier n’est pas une requête SOAP.
error-grpc-proto-missing = Le fichier { $path } est introuvable dans la collection.
error-grpc-proto-invalid = Le fichier .proto est illisible : { $message }
error-grpc-service-unknown = Le schéma n’a pas de service « { $service } ».
error-grpc-method-unknown = Le service { $service } n’a pas de méthode « { $method } ».
error-grpc-message-invalid = Le message ne correspond pas au schéma : { $message }
error-grpc-response-invalid = La réponse ne correspond pas au schéma : { $message }
error-grpc-reflection-failed = Le serveur n’a pas donné son schéma : { $message }
error-grpc-reflection-unavailable = Ce serveur n’offre pas la server reflection : indiquez un fichier .proto.
error-grpc-reflection-none = Demandez d’abord son schéma au serveur.
error-grpc-not-grpc = Le serveur a répondu par le statut HTTP { $status }, pas en gRPC.
error-grpc-metadata-invalid = La métadonnée « { $name } » n’est pas valide. Sa valeur doit être en ASCII, et en Base64 si le nom finit par -bin.
error-grpc-stream-ended = L’envoi est terminé pour cet appel.
error-grpc-schema-write = Le schéma n’a pas pu être écrit dans { $path } : { $message }

## MQTT (plan 48)
error-mqtt-refused = Le broker a refusé la connexion : { $reason } (code { $code }).
error-mqtt-topic-invalid = Le topic « { $topic } » n’est pas valide ici.
error-mqtt-qos-invalid = { $qos } n’est pas une qualité de service : 0, 1 ou 2.
error-mqtt-broker-invalid = L’adresse du broker doit commencer par mqtt://, mqtts://, ws:// ou wss:// : { $url }
error-mqtt-inflight = Trop de messages attendent d’être confirmés par le broker.

## MCP (plan 51)
error-mcp-untrusted = Approuvez cette collection pour lancer un serveur MCP : le fichier choisit le programme à exécuter.
error-mcp-command-missing = Donnez la commande qui lance le serveur MCP.
error-mcp-spawn = Impossible de lancer « { $command } » : { $message }
error-mcp-exited = Le serveur MCP s’est arrêté (code { $code }). Sa sortie d’erreur est dans les messages.
error-mcp-initialize = La connexion MCP n’a pas pu s’établir : { $message }
error-mcp-arguments-invalid = Les arguments de l’appel « { $name } » ne sont pas du JSON valide : { $message }
error-mcp-message-invalid = Le message doit être un objet JSON avec une clé « method ».
error-graphql-type-unknown = Le schéma n'a pas de type « { $name } ».
error-mcp-arguments = Arguments invalides : { $message }
error-mcp-collection-unknown = Collection « { $collection } » inconnue. Collections connues : { $known }.
error-mcp-confirm-refused = L'utilisateur a refusé cette action.
error-mcp-confirm-unavailable = « { $tool } » demande l'accord de l'utilisateur, et ce client ne peut pas le demander. L'utilisateur peut l'autoriser dans la section « mcp » de ufetch.yaml.
error-mcp-connection-limit = { $max } connexions ouvertes au plus. Fermez-en une d'abord.
error-mcp-connection-unknown = Connexion inconnue : { $id }
error-mcp-environment-forbidden = L'environnement « { $name } » est fermé aux agents. Environnements permis : { $allowed }.
error-mcp-host-forbidden = Une requête d'agent ne peut pas joindre « { $host } ». Hôtes permis : ceux des environnements, localhost et « mcp.allowedHosts » dans ufetch.yaml.
error-mcp-language-unknown = Langage « { $language } » inconnu. Disponibles : { $known }.
error-mcp-method-forbidden = Cet environnement est en lecture seule pour les agents : { $method } est refusé.
error-mcp-mode = « { $tool } » demande le mode « { $mode } ».
error-mcp-not-sendable = { $path } ne s'envoie pas seul. Utilisez realtime_connect.
error-mcp-override-field = Le champ « { $field } » ne peut pas être changé par un agent.
error-mcp-port = Le port { $port } ne peut pas être ouvert : { $message }
error-mcp-program-forbidden = Un agent ne peut pas lancer de programme local.
error-mcp-resource-unknown = Ressource inconnue : { $uri }
error-mcp-run-unknown = Exécution inconnue : { $id }
error-mcp-server-failed = Le serveur MCP a échoué : { $message }
error-mcp-soap-invalid = L'enveloppe ne respecte pas le schéma : { $message }
error-mcp-tool-unknown = Outil inconnu : { $name }
error-mcp-variable-secret = « { $name } » est secrète : seul l'utilisateur peut la changer.
error-stomp-refused = Refus du broker STOMP : { $message }
error-stomp-not-subscribed = Aucun abonnement en cours à « { $destination } ».
error-stomp-ack-unknown = Le message { $message } n’attend pas d’accusé.
error-stomp-destination-missing = Ce message n’a pas de destination STOMP.
error-codegen-stomp = Aucun code n’est généré pour une connexion STOMP.
error-spec-not-linked = Aucune spécification n’est liée ici.
error-spec-not-openapi = { $path } n’est pas un document OpenAPI 3 : seul OpenAPI se synchronise.
error-spec-path = { $path } n’est pas un chemin de spécification : prenez un fichier .yaml ou .json de la collection.
error-contract-spec-missing = Aucune spécification n’est liée à cette requête (opération { $operation }).
error-contract-operation-missing = L’opération « { $operation } » est absente de la spécification OpenAPI liée.
error-graphql-schema-invalid = Schéma GraphQL invalide : { $message }
error-schedule-cron-invalid = Expression cron invalide : { $field }.
error-schedule-cron-windows-unsupported = Cette expression cron n’est pas exprimable comme déclencheur du Planificateur de tâches Windows.
error-schedule-every-invalid = Intervalle invalide : { $value }.
error-schedule-os-failed = Le planificateur du système a échoué : { $command } : { $message }
error-schedule-os-unsupported = Le planificateur du système n’est pas pris en charge sur cette plateforme.
error-schedule-unknown = Planification inconnue : { $id }.
error-schedule-needs-when = Donnez --cron ou --every.
error-mock-rule-invalid = Règle de mock invalide dans { $path } : { $message }
error-mock-record-failed = L’enregistrement depuis l’API réelle a échoué : { $message }
error-mock-bind-failed = Impossible d’écouter sur { $address } : { $message }
error-mock-graphql-schema = Schéma GraphQL invalide : { $message }
error-mock-not-found = Aucune route de mock ne correspond à cette requête.
error-mock-example-unknown = Aucun exemple nommé « { $example } ».
error-mock-chaos = Échec simulé (chaos).
error-mock-soap-operation-unknown = Aucune opération SOAP ne correspond à l’enveloppe.
error-assistant-disabled = L’assistant est désactivé. Activez-le dans Paramètres → Assistant.
error-assistant-model-missing = Choisissez un modèle dans les paramètres Assistant.
error-assistant-llm-invalid = Le service de modèle a répondu HTTP { $status } sans réponse LLM lisible.
error-assistant-llm-error = L’appel au modèle a échoué (HTTP { $status }) : { $message }.
error-assistant-arguments = Le modèle a donné des arguments d’outil invalides : { $message }.
error-assistant-path-invalid = L’assistant ne peut pas proposer ce chemin : { $path }.
error-assistant-content-invalid = La proposition de l’assistant n’a pas de contenu valide pour { $path }.
error-assistant-write-tool = L’assistant n’appelle jamais un outil d’écriture : utilisez propose_change.
error-assistant-confirm-required = L’outil { $tool } demande votre confirmation dans u-fetch ; l’assistant ne peut pas l’appeler ici.
error-proxy-start-failed = Le proxy de capture n’a pas pu démarrer : { $message }
error-proxy-bind-failed = Impossible d’écouter sur { $address } : { $message }. Changez le port dans les paramètres.
error-proxy-ca-invalid = L’autorité de certification du proxy est inutilisable : { $message }
error-proxy-ca-store = Le magasin de certificats du système n’a pas pu être modifié : { $message }
error-proxy-capture-unknown = Cet échange n’est plus dans la capture.
error-proxy-request-truncated = Le body envoyé à { $url } dépasse la taille enregistrée : la requête importée serait incomplète. Augmentez la taille maximale dans les paramètres, puis capturez de nouveau.
error-plugin-permission-invalid = Permission de plugin inconnue : { $permission }. Attendu : network:hôte, files:dossier ou env:NOM.
error-plugin-manifest-invalid = Ce plugin ne peut pas être installé : { $message }
error-plugin-permission-denied = Le plugin « { $plugin } » a besoin d’un accès qui n’est pas accordé : { $permission }
error-plugin-load-failed = Le plugin « { $plugin } » ne peut pas être chargé : { $message }
error-plugin-fuel-exhausted = Le plugin « { $plugin } » a été arrêté : il calcule trop longtemps.
error-plugin-memory-limit = Le plugin « { $plugin } » a été arrêté : il demande trop de mémoire.
error-plugin-timeout = Le plugin « { $plugin } » a été arrêté : il ne répond pas.
error-plugin-failed = Le plugin « { $plugin } » a échoué : { $message }
error-plugin-invalid-input = Le plugin « { $plugin } » refuse ces données : { $message }
error-plugin-access-denied = Le plugin « { $plugin } » a tenté un accès non accordé : { $message }
error-plugin-not-found = Le plugin « { $plugin } » n’est pas installé.
error-plugin-disabled = Le plugin « { $plugin } » est installé mais pas actif dans cette collection.
error-plugin-nothing-pending = Choisissez d’abord un plugin à installer.
error-vars-function-invalid = L’appel « { $call } » est mal écrit : { $message }
error-load-invalid = Test de charge invalide : vérifiez « { $field } ».
error-load-scenario-empty = « { $scenario } » ne contient rien à envoyer.
error-load-protocol-unsupported = Les tests de charge ne prennent pas en charge ce type de requête : « { $name } ».
error-load-k6-unsupported = Ce test ne peut pas être écrit en script k6 ({ $feature }).
error-load-report-invalid = Ce fichier n’est pas un rapport de test de charge : { $message }
error-load-report-unknown = Ce rapport de test de charge n’existe plus.
error-load-threads = Impossible de démarrer les threads d’envoi : { $message }
error-load-aborted = Aucune réponse avant la fin du test
error-load-other = Autres échecs
error-load-disconnected = Connexion perdue
error-load-response-too-large = Réponse trop grande pour être vérifiée
error-agent-start-failed = Impossible de démarrer l’agent sur le port { $port } : { $message }
error-command-unknown = Commande inconnue : { $name }
error-agent-lost = L’agent n’est plus connecté.
error-browser-unsupported = Un navigateur ne permet pas « { $feature } ». Utilisez l’agent local (« ufetch serve ») ou l’application de bureau.
error-browser-blocked = Le navigateur a bloqué l’envoi vers { $url } : le serveur est injoignable, ou il n’autorise pas cette page (CORS). L’agent local (« ufetch serve ») n’a pas cette limite.
error-browser-redirect = { $url } redirige, et un navigateur ne montre pas la réponse d’une redirection non suivie. Utilisez l’agent local ou l’application de bureau.
error-browser-header = Un navigateur n’envoie pas l’en-tête « { $name } » à l’ouverture d’un WebSocket. Utilisez l’agent local ou l’application de bureau.
error-secret-vault-locked = Le coffre de secrets de ce navigateur est verrouillé.

# Relais d’équipe (plan 67)
error-relay-refused = Le relais a refusé ce jeton. Demandez un nouveau lien à votre équipe.
error-relay-host-refused = Le relais n’autorise pas l’hôte { $host }. La personne qui le gère peut l’ajouter à --allowed-hosts.
error-relay-hosts-missing = Un relais a besoin de la liste des hôtes qu’il peut joindre : --allowed-hosts api.example.com
error-relay-host-invalid = « { $host } » n’est pas un hôte. Attendu : api.example.com, *.example.com ou hôte:port.
error-relay-tokens-missing = Un relais a besoin du fichier des membres et de leurs jetons : --tokens membres.txt
error-relay-tokens-invalid = Fichier des jetons, ligne { $line } : { $reason }
error-relay-tokens-unreadable = Impossible de lire le fichier des jetons { $path } : { $message }
error-relay-lost = Le relais { $url } ne répond pas.
error-path-not-absolute = Écrivez le chemin complet du dossier : { $path } est relatif.
error-path-not-found = Le dossier { $path } n’existe pas.
error-path-secret = { $path } contient une clé privée : elle n’est jamais copiée dans une collection.
error-path-unknown = Le système ne donne pas l’emplacement de { $path }. Utilisez « Parcourir », ou écrivez son chemin.
error-path-too-large = { $path } est trop gros pour être déposé ici (32 Mo au plus). Utilisez « Parcourir », ou copiez-le dans le dossier de la collection.
error-settings-host-missing = Écrivez un hôte.
error-settings-host-invalid = « { $value } » n’est pas un hôte. Écrivez seulement son nom, sans https:// ni chemin.
error-settings-address-invalid = « { $value } » n’est pas une adresse IP, par exemple 10.0.0.5.
error-settings-header-invalid = « { $value } » n’est pas un nom d’en-tête : lettres, chiffres et tirets, sans espace.
error-settings-file-missing = Choisissez un fichier.
error-settings-list-invalid = Liste JSON invalide.
error-response-too-large-to-copy = Cette réponse est trop grosse pour le presse-papiers (32 Mo au plus). Enregistrez-la plutôt.
error-note-empty = Une note doit contenir du texte.
error-page-address-local = Refusé : une page publique ne peut pas faire joindre { $url }, une adresse de cet ordinateur ou du réseau local.
error-page-host-unknown = Aucune adresse trouvée pour { $host }.
error-page-redirects = Trop de redirections.
error-page-timeout = Le temps accordé à l’aperçu est écoulé.
error-page-too-large = Plus de { $max } Mo.
error-page-status = Le serveur a répondu { $status }.
error-page-wrong-type = Le serveur a répondu avec un autre contenu : { $type }.
error-page-unreadable = Cette page est illisible.
error-git-sign-in-needed = Le serveur n’a pas laissé entrer git : aucune clé ni aucun compte n’a été accepté. Réessayez pour répondre à ses questions. { $message }
error-git-host-changed = La clé de ce serveur n’est plus celle que vous aviez acceptée. Un autre serveur se fait peut-être passer pour lui : rien n’a été envoyé. Demandez à son administrateur. Si le changement est voulu, retirez l’ancienne clé avec « ssh-keygen -R », puis réessayez. { $message }
error-http-interrupted = La connexion s’est interrompue avant la fin de la réponse.
error-http-resume-refused = Le serveur a refusé d’envoyer la suite (statut { $status }). Ce qui a été reçu est gardé.
error-response-gone = Cette réponse n’est plus gardée : renvoyez la requête.
error-response-incomplete = La réponse est incomplète : ni scripts ni tests n’ont été lancés.
error-response-saved-unread = La réponse a été écrite directement dans un fichier : scripts et tests ont été lancés sans son corps.
error-response-too-large = La réponse dépasse 32 Mo : scripts et tests ont été lancés sans son corps.
error-desktop-only = Cet élément ne s’envoie que depuis l’application de bureau.
error-desktop-only-auth = L’authentification « { $type } » n’existe que dans l’application de bureau : la requête ne part pas sans elle.
error-feedback-unreachable = Le serveur de feedback est injoignable. Votre texte est gardé : renvoyez-le plus tard.
error-feedback-wait = Trop de feedbacks envoyés d’ici. Votre texte est gardé : réessayez dans { $minutes } min.
error-feedback-already-received = Ce texte a déjà été reçu.
error-feedback-email = Cette adresse e-mail n’est pas valide.
error-feedback-refused = Le serveur a refusé ce feedback ({ $reason }). Votre texte est gardé.
