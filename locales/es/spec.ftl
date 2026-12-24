## Especificaciones (plan 53)
spec-title = Especificaciones
spec-close = Cerrar
spec-save = Guardar la especificación
spec-none = Esta colección no tiene ningún archivo OpenAPI o AsyncAPI. Importe uno o escríbalo a partir de las peticiones.
spec-create = Crear a partir de la colección
spec-missing = { $name }: el archivo vinculado { $path } no existe.
spec-file = Archivo
spec-linked-to = Vinculado a
spec-unlinked = Sin vínculo
spec-whole-collection = Toda la colección
spec-tab-edit = Edición
spec-tab-sync = Sincronización
spec-editor = Texto de { $path }
spec-outline = Esquema del documento
spec-outline-filter = Buscar una operación o un esquema
spec-kind-operation = Operaciones
spec-kind-channel = Canales
spec-kind-message = Mensajes
spec-kind-schema = Esquemas
spec-diagnostics = { $count ->
    [0] Ninguna observación.
    [one] { $count } observación
   *[other] { $count } observaciones
}
spec-diagnostics-list = Observaciones
spec-level-error = Error
spec-level-warning = Advertencia
spec-level-info = Consejo
spec-to-collection = De la especificación a las peticiones
spec-to-collection-hint = Los scripts, los ejemplos y lo que usted cambió aquí se conservan. Un cambio sin marcar se volverá a proponer.
spec-in-sync = Las peticiones siguen la especificación.
spec-changes = Cambios de la especificación
spec-deleted-here = Esta petición se eliminó aquí.
spec-kept = Cambiado en ambos lados: se conserva el valor de aquí.
spec-apply = { $count ->
    [one] Aplicar { $count } cambio
   *[other] Aplicar { $count } cambios
}
spec-applied = Añadidas: { $added }, modificadas: { $modified }, eliminadas: { $removed }.
spec-from-collection = De las peticiones a la especificación
spec-from-collection-hint = Los esquemas, las extensiones y las operaciones que faltan aquí permanecen en el archivo. En YAML, solo se conservan los comentarios iniciales.
spec-compare = Comparar con la especificación
spec-up-to-date = La especificación ya dice todo esto.
spec-write = Escribir { $path }
spec-written = { $path } escrito.
spec-syntax = Sintaxis: { $message }
spec-not-a-spec = Este documento no tiene versión «openapi» ni «asyncapi».
spec-version = No se comprueba la estructura de { $format } { $version }.
spec-unknown = «{ $name }» no es un campo conocido aquí.
spec-required = Falta «{ $name }».
spec-since = «{ $name }» solo existe desde la versión { $version }.
spec-type = { $expected ->
    [string] Se espera un texto.
    [boolean] Se espera verdadero o falso.
    [list] Se espera una lista.
   *[object] Se espera un objeto.
}
spec-enum = Valores permitidos: { $allowed }.
spec-path-slash = La ruta «{ $path }» debe empezar por «/».
spec-status = «{ $status }» no es un código de estado.
spec-ref-missing = { $ref } no lleva a ninguna parte.
spec-operation-id = { $name } no tiene operationId.
spec-operation-id-unique = El operationId «{ $id }» se usa dos veces.
spec-operation-description = { $name } no tiene resumen ni descripción.
spec-operation-success = { $name } no describe ninguna respuesta correcta.
spec-operation-tag = La etiqueta «{ $tag }» no está declarada en «tags».
spec-parameter-description = El parámetro «{ $name }» no tiene descripción.
spec-path-parameters = «{ $name }» debe estar a la vez en la ruta { $path } y entre sus parámetros.
spec-path-duplicate = { $path } describe la misma ruta que otra.
spec-info-description = El documento no tiene descripción.
spec-message-payload = Este mensaje no tiene contenido ni ejemplo.
spec-unused-component = «{ $name }» no se utiliza.
