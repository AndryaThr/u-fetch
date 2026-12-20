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
error-window-open-failed = Impossible d’ouvrir une nouvelle fenêtre : { $reason }
