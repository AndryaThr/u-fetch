## Collections manager (plan 11)
collections-title = Collections
collections-new = New collection
collections-clone = Clone
collections-add = Add folder
collections-import = Import list
collections-export = Export list
collections-search = Search collections
collections-show-archived = Show archived
collections-favorites = Favorites
collections-move-hint = Alt+Up and Alt+Down move a favorite; you can also drag it.
collections-moved = { $name } moved to position { $position }.
collections-item-favorite = { $collection } › { $item }
collections-recents = Recent
collections-all = All collections
collections-empty = No collections yet. Create one, clone a repository or add an existing folder.
collections-no-match = No collection matches this search.
collections-missing = Folder not found
collections-relocate = Locate…
collections-branch = Branch
collections-archived = Archived
collections-favorite = Favorite: { $name }
collections-edit = Edit { $name }
collections-remove = Remove { $name }
collections-exported = Collection list exported.
collections-importing = Importing the collection list…
collections-import-progress = { $name }: { $phase } { $percent }%
collections-imported = { $count ->
    [one] One collection imported.
   *[other] { $count } collections imported.
}

## Dialogs
collection-create-title = New collection
collection-clone-title = Clone a repository
collection-edit-title = Edit “{ $name }”
collection-remove-title = Remove “{ $name }”
collection-name = Name
collection-url = Repository URL (HTTPS or SSH)
collection-folder = Parent folder
collection-folder-default = Leave empty to use { $folder }.
collection-browse = Browse…
collection-create = Create
collection-clone-progress = { $phase }: { $percent }%
collection-cancel = Cancel
collection-save = Save
collection-tags = Tags (comma-separated)
collection-color = Color
collection-color-value = Color value
collection-no-color = No color
collection-archive = Archived (hidden from the list)
collection-remove-files = Also delete the folder from disk
collection-remove-confirm = Remove
collection-delete-warning = The folder { $path } will be permanently deleted.
collection-unpushed-warning = This collection has uncommitted changes or commits that were never pushed. They will be lost.
collection-type-name = Type “{ $name }” to confirm
collection-delete-confirm = Delete permanently

## Collection tab
collection-unknown = This collection is no longer in the list.
collection-empty = The items of this collection are listed in the sidebar.

## Collection tree (plan 12)
tree-label = Items of { $name }
tree-root = Collection
tree-filter = Filter requests
tree-new-request = New request
tree-new-folder = New folder
tree-new-request-name = New request
tree-new-folder-name = New folder
tree-copy-name = { $name } copy
tree-rename = Rename
tree-duplicate = Duplicate
tree-delete = Delete
tree-delete-title = Delete “{ $name }”?
tree-delete-folder = The folder and everything in it will be deleted from disk.
tree-delete-item = The file will be deleted from disk.
tree-empty = This collection is empty. Create a request or a folder.
tree-issues = { $count ->
    [one] One file cannot be read
   *[other] { $count } files cannot be read
}

## Search (plan 12)
search-title = Search
search-query = Search names and content
search-scope = In
search-scope-all = All collections
search-running = Searching…
search-count = { $count ->
    [one] One match.
   *[other] { $count } matches.
}
search-truncated = Only the first { $max } are shown.
search-names = Names
search-content = Content
search-location = { $collection } · { $path }:{ $line }:{ $column }
search-empty = Nothing found.
search-replace-toggle = Replace
search-replace-with = Replace with
search-replace-regex = Regular expression
search-replace-preview = Preview
search-replace-preview-title = Replacement preview
search-replace-select-all = Select all
search-replace-select-none = None
search-replace-apply = Replace selected
search-replace-before = Before
search-replace-after = After
search-replace-count = { $count ->
    [one] 1 replacement
   *[other] { $count } replacements
}
search-replace-summary = { $files ->
    [one] One file
   *[other] { $files } files
} · { $count ->
    [one] one replacement
   *[other] { $count } replacements
}
search-replace-empty = Nothing to replace.
search-replace-skipped = { $count ->
    [one] 1 file skipped
   *[other] { $count } files skipped
}
search-replace-skipped-entry = { $path }: { $error }
search-replace-applied = Changed { $files } files · { $count } replacements.
search-replace-undone = Restored { $files } files.
search-replace-undo = Undo
tree-new-graphql = New GraphQL request
tree-new-graphql-name = New GraphQL request
tree-new-soap = New SOAP request
tree-new-soap-name = New SOAP request
