## Gestionnaire de collections (plan 11)
collections-title = Collections
collections-new = Nouvelle collection
collections-clone = Cloner
collections-add = Ajouter un dossier
collections-import = Importer la liste
collections-export = Exporter la liste
collections-search = Rechercher une collection
collections-show-archived = Afficher les archivées
collections-favorites = Favoris
collections-move-hint = Alt+Haut et Alt+Bas déplacent un favori ; vous pouvez aussi le glisser.
collections-moved = { $name } déplacé en position { $position }.
collections-item-favorite = { $collection } › { $item }
collections-recents = Récentes
collections-all = Toutes les collections
collections-empty = Aucune collection pour l’instant. Créez-en une, clonez un dépôt ou ajoutez un dossier existant.
collections-no-match = Aucune collection ne correspond à cette recherche.
collections-missing = Dossier introuvable
collections-relocate = Localiser…
collections-branch = Branche
collections-archived = Archivée
collections-favorite = Favori : { $name }
collections-edit = Modifier { $name }
collections-remove = Retirer { $name }
collections-exported = Liste des collections exportée.
collections-importing = Import de la liste des collections…
collections-import-progress = { $name } : { $phase } { $percent } %
collections-imported = { $count ->
    [one] Une collection importée.
   *[other] { $count } collections importées.
}

## Dialogues
collection-create-title = Nouvelle collection
collection-clone-title = Cloner un dépôt
collection-edit-title = Modifier « { $name } »
collection-remove-title = Retirer « { $name } »
collection-name = Nom
collection-url = URL du dépôt (HTTPS ou SSH)
collection-folder = Dossier parent
collection-folder-default = Laissez vide pour utiliser { $folder }.
collection-browse = Parcourir…
collection-create = Créer
collection-clone-progress = { $phase } : { $percent } %
collection-cancel = Annuler
collection-save = Enregistrer
collection-tags = Étiquettes (séparées par des virgules)
collection-color = Couleur
collection-color-value = Valeur de la couleur
collection-no-color = Sans couleur
collection-archive = Archivée (masquée de la liste)
collection-remove-files = Supprimer aussi le dossier du disque
collection-remove-confirm = Retirer
collection-delete-warning = Le dossier { $path } sera supprimé définitivement.
collection-unpushed-warning = Cette collection a des modifications non commitées ou des commits jamais poussés. Ils seront perdus.
collection-type-name = Tapez « { $name } » pour confirmer
collection-delete-confirm = Supprimer définitivement

## Onglet de collection
collection-unknown = Cette collection n’est plus dans la liste.
collection-empty = Les éléments de cette collection sont listés dans la barre latérale.

## Arbre de la collection (plan 12)
tree-label = Éléments de { $name }
tree-root = Collection
tree-filter = Filtrer les requêtes
tree-new-request = Nouvelle requête
tree-new-folder = Nouveau dossier
tree-new-request-name = Nouvelle requête
tree-new-folder-name = Nouveau dossier
tree-copy-name = { $name } copie
tree-rename = Renommer
tree-duplicate = Dupliquer
tree-delete = Supprimer
tree-delete-title = Supprimer « { $name } » ?
tree-delete-folder = Le dossier et tout son contenu seront supprimés du disque.
tree-delete-item = Le fichier sera supprimé du disque.
tree-empty = Cette collection est vide. Créez une requête ou un dossier.
tree-issues = { $count ->
    [one] Un fichier est illisible
   *[other] { $count } fichiers sont illisibles
}

## Recherche (plan 12)
search-title = Recherche
search-query = Rechercher dans les noms et le contenu
search-scope = Dans
search-scope-all = Toutes les collections
search-running = Recherche en cours…
search-count = { $count ->
    [one] Une occurrence.
   *[other] { $count } occurrences.
}
search-truncated = Seules les { $max } premières sont affichées.
search-names = Noms
search-content = Contenu
search-location = { $collection } · { $path }:{ $line }:{ $column }
search-empty = Aucun résultat.
search-replace-toggle = Remplacer
search-replace-with = Remplacer par
search-replace-regex = Expression régulière
search-replace-preview = Aperçu
search-replace-preview-title = Aperçu du remplacement
search-replace-select-all = Tout sélectionner
search-replace-select-none = Aucun
search-replace-apply = Remplacer la sélection
search-replace-before = Avant
search-replace-after = Après
search-replace-count = { $count ->
    [one] 1 remplacement
   *[other] { $count } remplacements
}
search-replace-summary = { $files ->
    [one] Un fichier
   *[other] { $files } fichiers
} · { $count ->
    [one] un remplacement
   *[other] { $count } remplacements
}
search-replace-empty = Rien à remplacer.
search-replace-skipped = { $count ->
    [one] 1 fichier écarté
   *[other] { $count } fichiers écartés
}
search-replace-skipped-entry = { $path } : { $error }
search-replace-applied = { $files } fichiers modifiés · { $count } remplacements effectués.
search-replace-undone = { $files } fichiers restaurés.
search-replace-undo = Annuler
tree-new-graphql = Nouvelle requête GraphQL
tree-new-graphql-name = Nouvelle requête GraphQL
tree-new-soap = Nouvelle requête SOAP
tree-new-soap-name = Nouvelle requête SOAP
