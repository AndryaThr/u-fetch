## Spécifications (plan 53)
spec-title = Spécifications
spec-close = Fermer
spec-save = Enregistrer la spécification
spec-none = Cette collection n’a pas de fichier OpenAPI ou AsyncAPI. Importez-en un, ou écrivez-en un d’après les requêtes.
spec-create = Créer d’après la collection
spec-missing = { $name } : le fichier lié { $path } n’existe pas.
spec-file = Fichier
spec-linked-to = Lié à
spec-unlinked = Aucun lien
spec-whole-collection = Toute la collection
spec-tab-edit = Édition
spec-tab-sync = Synchronisation
spec-editor = Texte de { $path }
spec-outline = Plan du document
spec-outline-filter = Chercher une opération ou un schéma
spec-kind-operation = Opérations
spec-kind-channel = Canaux
spec-kind-message = Messages
spec-kind-schema = Schémas
spec-diagnostics = { $count ->
    [0] Aucune remarque.
    [one] { $count } remarque
   *[other] { $count } remarques
}
spec-diagnostics-list = Remarques
spec-level-error = Erreur
spec-level-warning = Avertissement
spec-level-info = Conseil
spec-to-collection = De la spécification aux requêtes
spec-to-collection-hint = Les scripts, les exemples et ce que vous avez changé ici restent. Un changement non coché sera reproposé.
spec-in-sync = Les requêtes suivent la spécification.
spec-changes = Changements de la spécification
spec-deleted-here = Cette requête a été supprimée ici.
spec-kept = Changé des deux côtés : la valeur d’ici reste.
spec-apply = { $count ->
    [one] Appliquer { $count } changement
   *[other] Appliquer { $count } changements
}
spec-applied = Ajoutées : { $added }, modifiées : { $modified }, supprimées : { $removed }.
spec-from-collection = Des requêtes à la spécification
spec-from-collection-hint = Les schémas, les extensions et les opérations absentes d’ici restent dans le fichier. En YAML, seuls les commentaires de tête sont gardés.
spec-compare = Comparer à la spécification
spec-up-to-date = La spécification dit déjà tout cela.
spec-write = Écrire { $path }
spec-written = { $path } écrit.
spec-syntax = Syntaxe : { $message }
spec-not-a-spec = Ce document n’a pas de version « openapi » ou « asyncapi ».
spec-version = La structure de { $format } { $version } n’est pas vérifiée.
spec-unknown = « { $name } » n’est pas un champ connu ici.
spec-required = « { $name } » manque.
spec-since = « { $name } » n’existe que depuis la version { $version }.
spec-type = { $expected ->
    [string] Un texte est attendu.
    [boolean] Vrai ou faux est attendu.
    [list] Une liste est attendue.
   *[object] Un objet est attendu.
}
spec-enum = Valeurs permises : { $allowed }.
spec-path-slash = Le chemin « { $path } » doit commencer par « / ».
spec-status = « { $status } » n’est pas un code de statut.
spec-ref-missing = { $ref } ne mène à rien.
spec-operation-id = { $name } n’a pas d’operationId.
spec-operation-id-unique = L’operationId « { $id } » est utilisé deux fois.
spec-operation-description = { $name } n’a ni résumé ni description.
spec-operation-success = { $name } ne décrit aucune réponse de succès.
spec-operation-tag = Le tag « { $tag } » n’est pas déclaré dans « tags ».
spec-parameter-description = Le paramètre « { $name } » n’a pas de description.
spec-path-parameters = « { $name } » doit être à la fois dans le chemin { $path } et parmi ses paramètres.
spec-path-duplicate = { $path } décrit le même chemin qu’un autre.
spec-info-description = Le document n’a pas de description.
spec-message-payload = Ce message n’a ni contenu ni exemple.
spec-unused-component = « { $name } » n’est pas utilisé.
