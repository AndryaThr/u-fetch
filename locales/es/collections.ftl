## Gestor de colecciones (plan 11)
collections-title = Colecciones
collections-new = Nueva colección
collections-clone = Clonar
collections-add = Añadir carpeta
collections-import = Importar lista
collections-export = Exportar lista
collections-search = Buscar colecciones
collections-show-archived = Mostrar archivadas
collections-favorites = Favoritos
collections-move-hint = Alt+Arriba y Alt+Abajo mueven un favorito; también puede arrastrarlo.
collections-moved = { $name } movido a la posición { $position }.
collections-item-favorite = { $collection } › { $item }
collections-recents = Recientes
collections-all = Todas las colecciones
collections-empty = Aún no hay colecciones. Cree una, clone un repositorio o añada una carpeta existente.
collections-no-match = Ninguna colección coincide con esta búsqueda.
collections-missing = Carpeta no encontrada
collections-relocate = Localizar…
collections-branch = Rama
collections-archived = Archivada
collections-favorite = Favorito: { $name }
collections-edit = Editar { $name }
collections-remove = Quitar { $name }
collections-exported = Lista de colecciones exportada.
collections-importing = Importando la lista de colecciones…
collections-import-progress = { $name }: { $phase } { $percent } %
collections-imported = { $count ->
    [one] Una colección importada.
   *[other] { $count } colecciones importadas.
}

## Diálogos
collection-create-title = Nueva colección
collection-clone-title = Clonar un repositorio
collection-edit-title = Editar «{ $name }»
collection-remove-title = Quitar «{ $name }»
collection-name = Nombre
collection-url = URL del repositorio (HTTPS o SSH)
collection-folder = Carpeta superior
collection-folder-default = Déjelo vacío para usar { $folder }.
collection-browse = Examinar…
collection-create = Crear
collection-clone-progress = { $phase }: { $percent } %
collection-cancel = Cancelar
collection-save = Guardar
collection-tags = Etiquetas (separadas por comas)
collection-color = Color
collection-color-value = Valor del color
collection-no-color = Sin color
collection-archive = Archivada (oculta de la lista)
collection-remove-files = Eliminar también la carpeta del disco
collection-remove-confirm = Quitar
collection-delete-warning = La carpeta { $path } se eliminará definitivamente.
collection-unpushed-warning = Esta colección tiene cambios sin confirmar o commits que nunca se enviaron. Se perderán.
collection-type-name = Escriba «{ $name }» para confirmar
collection-delete-confirm = Eliminar definitivamente

## Pestaña de colección
collection-unknown = Esta colección ya no está en la lista.
collection-empty = Los elementos de esta colección aparecen en la barra lateral.

## Árbol de la colección (plan 12)
tree-label = Elementos de { $name }
tree-root = Colección
tree-filter = Filtrar solicitudes
tree-new-request = Nueva petición
tree-new-folder = Nueva carpeta
tree-new-request-name = Nueva petición
tree-new-folder-name = Nueva carpeta
tree-copy-name = { $name } copia
tree-rename = Renombrar
tree-duplicate = Duplicar
tree-delete = Eliminar
tree-delete-title = ¿Eliminar «{ $name }»?
tree-delete-folder = La carpeta y todo su contenido se eliminarán del disco.
tree-delete-item = El archivo se eliminará del disco.
tree-empty = Esta colección está vacía. Cree una petición o una carpeta.
tree-issues = { $count ->
    [one] Un archivo no se puede leer
   *[other] { $count } archivos no se pueden leer
}

## Búsqueda (plan 12)
search-title = Búsqueda
search-query = Buscar en nombres y contenido
search-scope = En
search-scope-all = Todas las colecciones
search-running = Buscando…
search-count = { $count ->
    [one] Una coincidencia.
   *[other] { $count } coincidencias.
}
search-truncated = Solo se muestran las { $max } primeras.
search-names = Nombres
search-content = Contenido
search-location = { $collection } · { $path }:{ $line }:{ $column }
search-empty = No se encontró nada.
search-replace-toggle = Sustituir
search-replace-with = Sustituir por
search-replace-regex = Expresión regular
search-replace-preview = Vista previa
search-replace-preview-title = Vista previa de la sustitución
search-replace-select-all = Seleccionar todo
search-replace-select-none = Ninguno
search-replace-apply = Sustituir selección
search-replace-before = Antes
search-replace-after = Después
search-replace-count = { $count ->
    [one] 1 sustitución
   *[other] { $count } sustituciones
}
search-replace-summary = { $files ->
    [one] Un archivo
   *[other] { $files } archivos
} · { $count ->
    [one] una sustitución
   *[other] { $count } sustituciones
}
search-replace-empty = Nada que sustituir.
search-replace-skipped = { $count ->
    [one] 1 archivo omitido
   *[other] { $count } archivos omitidos
}
search-replace-skipped-entry = { $path }: { $error }
search-replace-applied = { $files } archivos modificados · { $count } sustituciones.
search-replace-undone = { $files } archivos restaurados.
search-replace-undo = Deshacer
tree-new-graphql = Nueva solicitud GraphQL
tree-new-graphql-name = Nueva solicitud GraphQL
tree-new-soap = Nueva solicitud SOAP
tree-new-soap-name = Nueva solicitud SOAP
