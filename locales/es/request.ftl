## Editor de solicitud (plan 13)
request-loading = Cargando la solicitud…
request-missing = Esta solicitud ya no está en la colección.
request-saving = Guardando…
request-saved = Guardado
request-save-error = No se pudo guardar la solicitud.
request-method = Método
request-method-choose = Elegir un método
request-url = URL
request-url-placeholder = api.ejemplo.es/usuarios
request-send = Enviar
request-send-shortcut = Enviar (Ctrl+Intro)
request-cancel = Cancelar
request-tabs = Secciones de la solicitud
request-tab-params = Parámetros
request-tab-path = Ruta
request-tab-headers = Cabeceras
request-tab-body = Cuerpo
request-tab-auth = Auth.
request-tab-settings = Ajustes
request-tab-docs = Docs
request-docs = Documentación
request-docs-hint = Se admite Markdown.
request-split-label = Cambiar el tamaño del panel de respuesta
request-path-hint = Los parámetros escritos como `:nombre` en la URL aparecen aquí.
request-path-empty = No hay parámetros de ruta. Escribe `:nombre` en la URL para crear uno.
request-headers-implicit-hint = Estas cabeceras las calcula el núcleo al enviar la solicitud.
request-header-implicit = Cabecera implícita { $name }
request-header-computed = Se calcula al enviar

## Tablas clave / valor
request-kv-enabled-column = Activado
request-kv-name = Nombre
request-kv-value = Valor
request-kv-description = Descripción
request-kv-remove-column = Quitar
request-kv-enabled = Activar { $name }
request-kv-unnamed = fila sin nombre
request-kv-remove = Quitar la fila
request-kv-add = Añadir una fila
request-kv-bulk = Edición masiva
request-kv-bulk-hint = Una pareja `nombre: valor` por línea. Un # inicial desactiva la línea.
request-kv-empty = Aún no hay nada.

## Cuerpo
request-body-type = Tipo de cuerpo
request-body-none = Ninguno
request-body-json = JSON
request-body-xml = XML
request-body-text = Texto
request-body-html = HTML
request-body-javascript = JavaScript
request-body-form = Form-data
request-body-urlencoded = Codificado para URL
request-body-binary = Archivo binario
request-body-none-hint = No se envía cuerpo.
request-body-content = Contenido del cuerpo
request-body-field-type = Tipo
request-body-field-text = Texto
request-body-field-file = Archivo
request-body-content-type = Content-Type (opcional)
request-body-src = Archivo
request-body-src-placeholder = ./collection/ruta/archivo.bin
request-body-binary-hint = Ruta de un archivo dentro de la colección, se envía tal cual.

## Ajustes de la solicitud
request-settings-hint = Un campo vacío hereda la colección, la carpeta y el valor predeterminado.
request-tls-unverified = Verificación TLS desactivada: el servidor puede ser un impostor.
response-tls-unverified = TLS sin verificar
request-settings-inherit = Heredar
request-settings-yes = Sí
request-settings-no = No

## SOAP
request-soap-version = Versión SOAP
request-soap-action = Acción SOAP
request-soap-envelope = Sobre SOAP

## Respuesta (plan 13, ampliada por el plan 17)
request-response = Respuesta
request-response-empty = Envía la solicitud para ver la respuesta.
request-response-sending = Enviando…
request-response-streaming = Recibiendo eventos…
request-response-cancelled = Solicitud cancelada.
request-response-stage-dns = DNS: { $ms }
request-response-stage-connect = TCP: { $ms }
request-response-stage-tls = TLS: { $ms }
request-response-stage-headers = HTTP { $status } { $version }
request-response-progress = Recibido { $down }, enviado { $up }
request-response-redirects = { $count ->
    [one] { $count } redirección
   *[other] { $count } redirecciones
}
request-response-loading-body = Cargando el cuerpo…
request-response-body-error = No se pudo cargar el cuerpo: { $message }
request-response-body-empty = Cuerpo vacío.
request-response-truncated = Solo se muestran { $shown } de { $total }.

## Scripts (plan 26)
request-tab-scripts = Scripts
scripts-pre-request = Antes de enviar
scripts-post-response = Después de la respuesta
scripts-pre-hint = Se ejecuta antes de enviar. La solicitud, las variables y las cookies se pueden modificar.
scripts-post-hint = Se ejecuta tras la respuesta, con pm.response y pm.test.
scripts-untrusted = Los scripts están bloqueados hasta que se apruebe esta colección.
scripts-approve = Aprobar scripts
scripts-dialect = Dialecto de scripts
scripts-convert = Convertir a pm
scripts-converted = Script convertido a pm.
scripts-convert-left = Para convertir a mano:
scripts-convert-line = línea { $line }: { $code }
scripts-convert-unread = línea { $line }: error de sintaxis, no se ha convertido nada
scripts-blocked = Scripts omitidos: esta colección no está aprobada.
viewer-tab-tests = Pruebas
viewer-tab-visualizer = Visualización
viewer-tab-console = Consola
viewer-tests-empty = Los scripts no ejecutaron ninguna prueba.
viewer-test-pass = SUPERADA
viewer-test-fail = FALLIDA
viewer-test-skip = OMITIDA
viewer-test-line = línea { $line }
viewer-console-filter = Mostrar
viewer-console-filter-all = Todo
viewer-console-filter-log = Registros
viewer-console-filter-warn = Avisos
viewer-console-filter-error = Errores
viewer-console-filter-network = Red
viewer-console-search = Filtrar mensajes
viewer-console-empty = No hay mensajes.
viewer-console-network-ok = { $method } { $url } → HTTP { $code }
viewer-console-network-error = { $method } { $url } — { $error }

## Aserciones y snapshots (plan 27)
viewer-json-tree = JSON de la respuesta
assertion-menu-label = Generar una aserción
assertion-menu-equal = Igual a
assertion-menu-type = Tipo
assertion-menu-exists = Existe
assertion-menu-regex = Coincide con una regex
assertion-menu-length = Longitud
assertion-menu-schema = Esquema de la respuesta completa
assertion-menu-schema-remove = Dejar de esperar un esquema
snapshot-open = Fijar como referencia
snapshot-name = Nombre del snapshot
snapshot-ignore = JSONPaths ignorados (separados por comas)
snapshot-ignore-placeholder = $.timestamp, $..id
snapshot-save = Guardar el snapshot
snapshot-saved = Snapshot guardado en { $path }.
request-kv-add-param = Añadir un parámetro
request-kv-add-header = Añadir un encabezado
request-kv-add-field = Añadir un campo
request-kv-empty-param = Esta petición no tiene parámetros.
request-kv-empty-header = Ningún encabezado aparte de los automáticos.
request-kv-empty-field = Este formulario no tiene campos.
request-kv-descriptions = Descripciones
request-kv-move = Arrastrar para mover, o Alt+↑ y Alt+↓ en la fila
request-kv-move-hint = Alt+Arriba y Alt+Abajo mueven la fila.
request-kv-move-column = Mover
request-headers-implicit-count = Añadidos automáticamente ({ $count })
request-kv-restore = Deshacer la eliminación
request-send-more = Otras formas de enviar
request-send-save = Enviar y guardar en un archivo
receive-saving = Guardando «{ $name }»…
receive-live = Recibiendo…
receive-live-text = Texto recibido hasta ahora
receive-progress = Progreso
receive-progress-of = { $down } recibidos de { $total }.
receive-only = { $down } recibidos.
receive-rate = { $rate }/s
receive-left = quedan { $time }
receive-large-title = Este archivo es grande: no se recibe nada más sin su acuerdo.
receive-large-hint = El tiempo que pase aquí no cuenta para el tiempo de espera de la solicitud. El umbral se ajusta en la configuración de las respuestas.
receive-file-name = Nombre
receive-file-type = Tipo
receive-file-size = Tamaño
receive-file-place = Ubicación
receive-size-unknown = No anunciado por el servidor ({ $received } ya recibidos)
receive-free-space = Espacio libre en el navegador
receive-space-short = El navegador no tiene espacio suficiente para este archivo.
receive-save = Guardar en un archivo
receive-anyway = Recibir de todos modos
receive-incomplete = Respuesta incompleta.
receive-stopped = Detenida antes del final.
receive-timed-out = Se agotó el tiempo de espera de la solicitud.
receive-not-resumable = El servidor no permite pedir el resto.
receive-restarted = El servidor no pudo enviar solo el resto: se recibió todo de nuevo desde el principio.
receive-resume = Reanudar
receive-resume-save = Reanudar y guardar
receive-timeout-setting = Cambiar el tiempo de espera
receive-saved = Guardada en un archivo
receive-file-save = Guardar
preview-image-failed = No se puede mostrar esta imagen.
preview-pdf-failed = No se puede mostrar este PDF.
preview-pdf-locked = Este PDF está protegido con contraseña: guárdelo para abrirlo.
preview-pdf-page = Página { $number }
preview-pdf-pages = PDF, { $count -> 
    [one] { $count } página
   *[other] { $count } páginas
 }
