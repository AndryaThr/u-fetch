## Automatizaciones (plan 31)
tree-new-automation = Nueva automatización
tree-new-automation-name = Nueva automatización
tab-automation = Automatización
automation-missing = Esta automatización ya no existe.
automation-steps = Pasos
automation-step = Paso
automation-steps-empty = Todavía no hay pasos. Arrastre aquí peticiones desde el árbol o use el botón +.
automation-steps-resize = Cambiar el tamaño de la lista de pasos
automation-run-resize = Cambiar el tamaño del panel de ejecución
automation-add = Añadir un paso
automation-add-request = Añadir una petición de la colección
automation-add-http = Añadir una petición HTTP nueva
automation-settings = Entradas y valores por defecto
automation-step-actions = Acciones del paso { $step }
automation-remove = Quitar el paso
automation-run-from = Ejecutar desde este paso
automation-start = Ejecutar
automation-start-shortcut = Ejecutar (Ctrl+Intro)
automation-step-by-step = Paso a paso
automation-next = Paso siguiente
automation-pause = Pausar
automation-resume = Reanudar
automation-stop = Detener
automation-step-id = Identificador del paso, usado en las referencias
automation-step-shared = Usa «{ $name }» de la colección
automation-step-changed = Usa «{ $name }» con cambios propios de este paso
automation-step-own = Petición propia de esta automatización
automation-override-reset = Descartar los cambios
automation-detach = Separar
automation-detach-hint = Copiar la petición en esta automatización para que ya no siga a la colección
automation-attach = Añadir a la colección
automation-attach-hint = Guardar esta petición en la colección y usarla desde allí
automation-tab-extract = Extraer
automation-tab-timing = Tiempo
automation-tab-errors = Errores
automation-extract = Valores que extraer
automation-extract-hint = Los pasos siguientes los leen con {"{{"}steps.{ $step }.nombre{"}}"}.
automation-extract-from = Origen
automation-extract-pattern = Ruta, nombre o patrón
automation-extract-default = Por defecto
automation-extract-secret = Secreto
automation-extract-save = Al entorno
automation-extract-add = Extraer { $name }
automation-from-body = Cuerpo (JSONPath)
automation-from-xpath = Cuerpo (XPath)
automation-from-header = Cabecera
automation-from-cookie = Cookie
automation-from-status = Estado
automation-from-regex = Expresión regular
automation-from-script = Script
automation-with = Variables de este paso
automation-with-hint = Sustituyen a las de la colección y del entorno, solo en este paso.
automation-none = Ninguno
automation-delay = Espera antes de la petición siguiente (ms, o mín-máx)
automation-delay-before = Espera adicional antes de este paso (ms)
automation-timeout = Duración máxima de una petición (ms)
automation-connect-timeout = Duración máxima de conexión (ms)
automation-rate-requests = Límite de frecuencia: peticiones
automation-rate-seconds = Límite de frecuencia: cada cuántos segundos
automation-max-duration = Duración total máxima (ms)
automation-on-error = Si el paso falla
automation-on-error-default = Por defecto ({ $value })
automation-on-error-stop = Detener
automation-on-error-continue = Continuar
automation-if = Ejecutar solo si
automation-expect = Estados esperados
automation-expect-any = Cualquiera
automation-retry = Reintentos
automation-retry-max = Número máximo
automation-retry-backoff = Espera antes de reintentar (ms)
automation-retry-factor = Multiplicar la espera por
automation-retry-status = Reintentar con los estados
automation-retry-timeout = Reintentar si se agota el tiempo
automation-reauth = Nueva conexión
automation-reauth-hint = Si el servidor rechaza la petición, repetir el paso de conexión y reenviarla una vez.
automation-reauth-step = Paso de conexión
automation-reauth-status = Con los estados
automation-inputs = Entradas
automation-inputs-hint = Valores que se piden antes de cada ejecución. Los pasos los leen con {"{{"}inputs.nombre{"}}"}.
automation-defaults = Valores por defecto de los pasos
automation-run = Ejecución
automation-timeline = Cronología
automation-response = Respuesta
automation-response-hint = Elija un valor para extraerlo.
automation-response-empty = Ejecute la automatización y elija un paso para ver su respuesta.
automation-run-empty = Todavía no se ha ejecutado.
automation-past = Ejecuciones
automation-past-pick = Elegir una ejecución
automation-state = Resultado
automation-status = Estado
automation-duration = Duración
automation-previous = Ejecución anterior
automation-values = Valores y errores
automation-state-passed = Superado
automation-state-failed = Fallido
automation-state-timeout = Tiempo agotado
automation-state-skipped = Omitido
automation-state-cancelled = Detenido
automation-outcome-passed = Completada en { $duration }
automation-outcome-failed = Fallida tras { $duration }
automation-outcome-stopped = Detenida tras { $duration }
automation-outcome-expired = Duración máxima alcanzada tras { $duration }
automation-rerun = Nueva conexión
automation-attempts = { $count } intentos
automation-delta = { $value } ms
automation-ms = { $value } ms
automation-seconds = { $value } s
automation-paused = En pausa
automation-sending = Enviando…
automation-waiting-delay = Empieza en { $seconds } s
automation-waiting-retry = Reintento en { $seconds } s
automation-waiting-rateLimit = Frecuencia limitada: { $seconds } s

## Bucles y grupos (plan 32)
automation-add-group = Añadir un grupo
automation-group = Grupo
automation-group-count = { $count ->
    [one] Grupo de un paso
   *[other] Grupo de { $count } pasos
}
automation-group-empty = Grupo vacío. Arrastre aquí peticiones.
automation-group-enter = Mover al grupo anterior
automation-group-leave = Sacar del grupo
automation-tab-loop = Bucle
automation-loop-mode = Repetir
automation-loop-none = No
automation-loop-forEach = Por cada elemento de una lista
automation-loop-times = Un número de veces
automation-loop-while = Mientras
automation-loop-until = Hasta que
automation-loop-source = Lista
automation-loop-source-expression = Expresión
automation-loop-source-list = Valores
automation-loop-source-file = Archivo CSV o JSON
automation-loop-expression = Expresión de la lista
automation-loop-list = Valores, separados por comas
automation-loop-file = Ruta del archivo en la colección
automation-loop-as = Nombre del elemento
automation-loop-count = Número de veces
automation-loop-condition = Condición
automation-loop-max = Número máximo de iteraciones
automation-loop-delay = Espera entre iteraciones (ms, o mín-máx)
automation-loop-break = Detener el bucle si
automation-loop-on-error = Si falla una iteración
automation-loop-on-error-stop = Detener el bucle
automation-loop-on-error-skip = Pasar a la siguiente
automation-loop-on-error-retry = Repetirla una vez
automation-loop-collect = Elementos que acumular (JSONPath)
automation-loop-collect-hint = Los pasos siguientes leen los elementos con {"{{"}steps.{ $step }.collected{"}}"}.
automation-loop-variables = Dentro del bucle: { $names }.
automation-iteration = Iteración { $index }
automation-iteration-of = Iteración { $index } de { $count }
automation-iterations = { $count ->
    [one] { $count } iteración
   *[other] { $count } iteraciones
}
automation-iterations-failed = { $count } con error
automation-collected = { $count ->
    [one] { $count } elemento
   *[other] { $count } elementos
}
automation-timeline-hidden = No se muestran { $count } resultados anteriores.
automation-timeline-more = Mostrar más

## Paginación y archivos (plan 33)
automation-tab-collect = Páginas y archivos
automation-paginate = Paginación
automation-paginate-page = Número de página
automation-paginate-offset = Desplazamiento
automation-paginate-cursor = Cursor
automation-paginate-link-header = Enlace del encabezado Link
automation-paginate-next-url = Dirección de la página siguiente en la respuesta
automation-paginate-param = Parámetro
automation-paginate-start = Primer valor
automation-paginate-step = Incremento
automation-paginate-limit = Elementos por página
automation-paginate-limitParam = Parámetro del número de elementos
automation-paginate-next-cursor = Cursor siguiente (JSONPath)
automation-paginate-next-next-url = Dirección siguiente (JSONPath)
automation-paginate-custom = La página siguiente la lee un extractor «{ $from }». Modifíquelo en el archivo.
automation-paginate-stopWhen = Detener después de una página si
automation-paginate-maxPages = Número máximo de páginas
automation-paginate-end-page = Se detiene en la primera página vacía, o más corta que el número de elementos por página.
automation-paginate-end-offset = Se detiene en la primera página más corta que el número de elementos por página.
automation-paginate-end-cursor = Se detiene cuando la respuesta ya no tiene cursor.
automation-paginate-end-link-header = Se detiene cuando la respuesta ya no enlaza a una página siguiente.
automation-paginate-end-next-url = Se detiene cuando la respuesta ya no tiene dirección siguiente.
automation-page = Página { $index }
automation-pages = { $count ->
    [one] { $count } página
   *[other] { $count } páginas
}
automation-outputs = Archivos
automation-outputs-hint = Se escriben al terminar la automatización.
automation-outputs-step-hint = Se escriben cada vez que termina el paso.
automation-output-add = Añadir un archivo
automation-output-new = Archivo nuevo
automation-output-remove = Quitar este archivo
automation-output-from = Contenido
automation-output-file = Archivo, en la colección o ruta completa
automation-output-format = Formato
automation-output-format-pick = Elegir un formato
automation-output-format-json = JSON
automation-output-format-jsonl = JSON Lines
automation-output-format-csv = CSV
automation-output-format-raw = Tal como se recibe
automation-output-mode = Si el archivo existe
automation-output-mode-overwrite = Reemplazarlo
automation-output-mode-append = Escribir al final
automation-output-mode-timestamped = Crear otro, con fecha
automation-output-columns = Columnas (todas si está vacío)
automation-output-separator = Separador
automation-output-tab = Tabulación
automation-output-header = Escribir los nombres de las columnas
automation-output-per-page = Un archivo por página
automation-output-secrets = Escribir los valores secretos en claro
automation-output-tracked = Este archivo se añadiría al repositorio git.
automation-output-ignore = Ignorarlo
automation-output-written = { $count ->
    [one] { $count } elemento
   *[other] { $count } elementos
} · { $size } KB
automation-outputs-hidden = { $count ->
    [one] { $count } archivo más
   *[other] { $count } archivos más
}
automation-resume-page = Reanudar en la página { $page }
automation-resume-hint = El paso «{ $step }» se interrumpió. Se repiten los pasos anteriores y luego se completan sus archivos.
automation-connection = Conexión
automation-tab-actions = Acciones
automation-connection-hint = Una conexión con nombre sigue abierta para los pasos siguientes, que la retoman con el mismo nombre.
automation-actions-hint = Una clave por acción: message, send, emit, expect, wait o close.
automation-actions-invalid = El JSON está incompleto o contiene una clave distinta de ws, sse, sio, override y actions.
automation-add-session = Conexión en tiempo real
