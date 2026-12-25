# Aide : mots
cli-help-usage = Uso:
cli-help-arguments = Argumentos
cli-help-options = Opciones
cli-help-commands = Comandos
cli-help-command = COMANDO

# Commandes
cli-command-ufetch = Envía solicitudes y ejecuta colecciones desde la terminal.
cli-command-send = Envía una solicitud y muestra su respuesta.
cli-command-run = Ejecuta una colección, una carpeta, una solicitud, una automatización o un archivo de Postman.
cli-command-import = Importa un archivo o una dirección en una colección.
cli-command-export = Exporta una colección, una carpeta o un entorno.
cli-command-convert = Convierte un archivo sin añadirlo a sus colecciones.
cli-command-fmt = Reescribe los archivos de una colección en su forma estándar.
cli-command-migrate = Reescribe una colección en el formato de archivo actual.
cli-command-configure = Escribe un perfil con las opciones indicadas.
cli-command-settings = Lee y cambia los ajustes.
cli-command-settings-list = Muestra los ajustes aplicados.
cli-command-settings-get = Muestra un ajuste.
cli-command-settings-set = Cambia un ajuste.
cli-command-settings-reset = Vuelve al valor predeterminado.
cli-command-settings-edit = Abre el archivo de ajustes en su editor.
cli-command-settings-path = Muestra la ruta del archivo de ajustes.
cli-command-collections = Gestiona la lista de colecciones.
cli-command-collections-list = Muestra las colecciones conocidas.
cli-command-collections-add = Añade una colección existente a la lista.
cli-command-collections-new = Crea una colección.
cli-command-collections-clone = Clona un repositorio git y lo añade a la lista.
cli-command-collections-remove = Quita una colección de la lista.
cli-command-collections-fav = Añade una colección a los favoritos.
cli-command-collections-unfav = Quita una colección de los favoritos.
cli-command-collections-trust = Autoriza los scripts de una colección.
cli-command-collections-untrust = Deja de autorizar los scripts de una colección.
cli-command-collections-tag = Sustituye las etiquetas de una colección.
cli-command-collections-export = Exporta la lista de colecciones.
cli-command-collections-import = Importa una lista de colecciones y clona las que faltan.
cli-command-secrets = Gestiona los valores secretos de una colección.
cli-command-secrets-list = Muestra las variables secretas e indica si tienen valor.
cli-command-secrets-set = Guarda un valor secreto, leído de la entrada estándar.
cli-command-secrets-delete = Elimina un valor secreto.
cli-command-secrets-edit = Edita los secretos de equipo de un entorno en su editor.
cli-command-secrets-recipients = Gestiona quién puede leer los secretos de equipo.
cli-command-secrets-recipients-list = Muestra su clave pública y los destinatarios.
cli-command-secrets-recipients-add = Añade un destinatario y vuelve a cifrar los secretos de equipo.
cli-command-secrets-recipients-remove = Quita un destinatario y vuelve a cifrar los secretos de equipo.
cli-command-completions = Muestra el script de autocompletado de un shell.

# Options communes
cli-option-help = Muestra esta ayuda.
cli-option-version = Muestra la versión.
cli-option-profile = Lee opciones de un perfil: un archivo o el nombre de uno de sus perfiles. Repetible, gana el último.
cli-option-lang = Idioma de los mensajes.
cli-option-output-format = Formato del resultado: texto, un documento JSON o un objeto JSON por línea.
cli-option-no-color = Muestra sin colores.
cli-option-quiet = Muestra solo el resultado y los fallos.
cli-option-verbose = Muestra más detalles.
cli-option-environment = Entorno que se usará: un nombre, un identificador o un archivo.
cli-option-globals = Archivo de variables globales.
cli-option-env-var = Define una variable de entorno de la solicitud: nombre=valor. Repetible.
cli-option-env-var-from-env = Define una variable secreta desde una variable del sistema: nombre=VARIABLE. Repetible.
cli-option-global-var = Define una variable global: nombre=valor. Repetible.
cli-option-timeout-request = Duración máxima de una solicitud, en milisegundos.
cli-option-insecure = No comprueba los certificados TLS.
cli-option-trust = Autoriza los scripts solo para esta ejecución.
cli-option-persist-variables = Guarda las variables modificadas por los scripts.
cli-option-update-snapshots = Sustituye los snapshots en lugar de compararlos.

# send
cli-option-request = Solicitud que se enviará: identificador, nombre, ruta en la colección o archivo.
cli-option-send-collection = Colección de la solicitud: una carpeta o un nombre conocido. De forma predeterminada, la de la carpeta actual.
cli-option-header = Añade o sustituye una cabecera: «Nombre: valor». Repetible.
cli-option-include = Muestra también las cabeceras de la respuesta.
cli-option-send-output = Escribe el cuerpo de la respuesta en un archivo.
cli-option-send-duration = Termina una sesión en tiempo real tras este tiempo (500ms, 10s, 2m).
cli-option-send-messages = Termina una sesión en tiempo real tras este número de mensajes recibidos.

# run
cli-option-target = Colección, carpeta o archivo: una ruta o un nombre conocido.
cli-option-iterations = Número de iteraciones. De forma predeterminada, una por línea de datos.
cli-option-iteration-data = Archivo CSV o JSON con los datos de cada iteración.
cli-option-delay-request = Pausa entre dos solicitudes, en milisegundos.
cli-option-bail = Se detiene en el primer fallo.
cli-option-reporters = Informes que se generarán, separados por comas.
cli-option-reporter-json-export = Archivo del informe JSON.
cli-option-reporter-junit-export = Archivo del informe JUnit.
cli-option-reporter-html-export = Archivo del informe HTML.
cli-option-export-environment = Escribe el entorno tras la ejecución en un archivo de Postman, sin valores secretos.
cli-option-input = Entrada de la automatización: nombre=valor. Repetible.
cli-option-input-from-env = Entrada de la automatización leída de una variable del sistema: nombre=VARIABLE. Repetible.
cli-option-from-step = Empieza la automatización en este paso.
cli-option-resume = Continúa la última ejecución interrumpida de la automatización.
cli-option-run-output = Archivo escrito por la automatización, en lugar del que define.

# import, export, convert
cli-option-source = Archivo o dirección que se leerá.
cli-option-into = Añade el contenido a esta colección o carpeta.
cli-option-directory = Carpeta de la colección.
cli-option-strict = Falla antes de escribir si algo no se puede convertir con exactitud.
cli-option-format = Formato del resultado.
cli-option-output = Archivo que se escribirá. De forma predeterminada, se muestra el resultado.
cli-option-convert-output = Archivo o carpeta que se escribirá.

# fmt, configure
cli-option-check = No cambia nada y falla si un archivo no está en su forma estándar.
cli-option-file = Perfil que se escribirá, en YAML o JSON.
cli-option-command = Comando del perfil. Sus opciones se pueden indicar entonces aquí.
cli-option-from = Parte de un perfil existente.
cli-option-default = Escribe su perfil predeterminado, aplicado a todos los comandos.

# settings
cli-option-scope = Sus ajustes o los de la colección.
cli-option-collection = Colección: una carpeta o un nombre conocido.
cli-option-key = Nombre del ajuste, por ejemplo requestDefaults.timeoutMs.
cli-option-value = Nuevo valor. Las listas y los objetos se escriben en JSON.

# collections
cli-option-name = Nombre de la colección.
cli-option-url = Dirección del repositorio git.
cli-option-delete-files = Elimina también los archivos. Se rechaza si hay trabajo sin enviar.
cli-option-tags = Nuevas etiquetas. Sin ninguna, se quitan las etiquetas.
cli-option-collections-import-file = Lista que se importará, tal como la escribe la exportación.
cli-option-collections-import-directory = Carpeta donde se clonan las colecciones que faltan.

# secrets
cli-option-secrets-set-name = Nombre de la variable secreta.
cli-option-secrets-delete-name = Nombre de la variable secreta.
cli-option-secrets-list-environment = Nombre o identificador del entorno. De forma predeterminada, todos.
cli-option-secrets-set-environment = Nombre o identificador del entorno. De forma predeterminada, el activo.
cli-option-secrets-delete-environment = Nombre o identificador del entorno. De forma predeterminada, el activo.
cli-option-secrets-edit-environment = Entorno cuyos secretos de equipo desea editar.
cli-option-from-env = Lee el valor de esta variable del sistema.
cli-option-team = Usa el archivo cifrado compartido con el equipo.
cli-option-secrets-recipients-add-name = Nombre de la persona.
cli-option-public-key = Clave pública de la persona, que empieza por age1.
cli-option-shell = Shell que se completará.

# Messages
cli-error = Error: { $message }
cli-size-b = { $value } B
cli-size-kb = { $value } kB
cli-size-mb = { $value } MB
cli-report-written = Informe escrito: { $file }
cli-output-written =
    { $file }: { $items ->
        [one] { $items } elemento
       *[other] { $items } elementos
    } ({ $size })
cli-resume-hint = Vuelva a ejecutar el mismo comando con --resume para continuar.
cli-pages =
    { $count ->
        [one] { $count } página
       *[other] { $count } páginas
    }
cli-iterations =
    { $count ->
        [one] { $count } iteración
       *[other] { $count } iteraciones
    }
cli-collected =
    { $count ->
        [one] { $count } elemento
       *[other] { $count } elementos
    }
cli-request-skipped = Un script omitió esta solicitud.
cli-import-approximations = Convertidos con diferencias: { $count }
cli-import-ignored = Sin convertir: { $count }
cli-imported =
    { $requests ->
        [one] { $requests } solicitud importada
       *[other] { $requests } solicitudes importadas
    } en { $path }
cli-converted =
    { $requests ->
        [one] { $requests } solicitud convertida
       *[other] { $requests } solicitudes convertidas
    } en { $path }
cli-file-written = Archivo escrito: { $file }
cli-export-others = Otros archivos no mostrados: { $files }. Use --output para escribirlos.
cli-secrets-left-out = Valores secretos no escritos: { $count }. Use import para guardarlos.
cli-fmt-check = Archivos por reescribir: { $count }
cli-fmt-done = Archivos reescritos: { $count }, ya conformes: { $unchanged }
cli-migrate-done = Archivos migrados: { $count }, ya actualizados: { $unchanged }
cli-setting-set = { $key } cambiado en { $file }
cli-setting-reset = { $key } quitado de { $file }
cli-settings-reset = Todos los ajustes quitados de { $file }
cli-missing = (carpeta no encontrada)
cli-collections-empty = Todavía no hay colecciones. Cree una con ufetch collections new.
cli-collection-added = { $name } añadida: { $path }
cli-collection-created = { $name } creada: { $path }
cli-collection-removed = { $name } quitada de la lista. Sus archivos siguen en { $path }
cli-collection-deleted = { $name } eliminada con sus archivos.
cli-collection-trusted = Los scripts de { $name } están autorizados.
cli-collection-untrusted = Los scripts de { $name } ya no están autorizados.
cli-collection-tagged = Etiquetas de { $name } cambiadas.
cli-collection-favorite = { $name } está en los favoritos.
cli-collection-not-favorite = { $name } ya no está en los favoritos.
cli-secret-prompt = Valor de { $name } (será visible; termine con Ctrl+Z y Entrar, o Ctrl+D):
cli-secrets-empty = Ninguna variable secreta.
cli-secret-set = Secreto { $name } guardado para { $environment }.
cli-secret-deleted = Secreto { $name } eliminado para { $environment }.
cli-secret-edited =
    { $count ->
        [0] Ningún secreto de equipo para { $environment }.
        [one] { $count } secreto de equipo guardado para { $environment }.
       *[other] { $count } secretos de equipo guardados para { $environment }.
    }
cli-public-key = Su clave pública: { $key }
cli-configured = Perfil escrito para { $command }: { $file }
# scan
cli-command-scan = Detecta secretos en archivos o en el índice de git.
cli-option-paths = Archivos o carpetas que analizar. Por defecto, la carpeta actual.
cli-option-staged = Analiza solo los archivos preparados en git.
cli-scan-clean = Ningún secreto encontrado en { $files } archivos.
cli-scan-found = { $count } secreto(s) encontrado(s) en { $files } archivos.

# watch (plan 40)
cli-option-watch = Vuelve a ejecutar la cible cuando cambia un archivo vigilado o a intervalo fijo.
cli-option-watch-path = Carpeta o archivo externo que vigilar además de la colección. Repetible.
cli-option-interval = Intervalo de reejecución del modo watch: 500ms, 10s, 2m…
cli-watch-waiting = Modo watch: Ctrl+C para detener.
cli-watch-stopped = Modo watch detenido: { $runs } ejecuciones.
cli-watch-regression = Regresión: { $tests }
cli-watch-test-failed = ✗ { $name } — { $error }
cli-option-import-fetch-schemas = Descarga los esquemas que cita el WSDL, sin listarlos antes.

# mcp (plan 52)
cli-command-mcp = Permite a agentes de IA listar y enviar las solicitudes de una colección, como servidor MCP.
cli-option-workspace = Colección que exponer: una carpeta o un nombre conocido. Repetible. Por defecto, la carpeta actual.
cli-option-mode = Lo que pueden hacer los agentes. Por defecto, la sección «mcp» de ufetch.yaml; si no, execute.
cli-option-http = Escucha en 127.0.0.1 en lugar de la entrada y la salida estándar.
cli-option-port = Puerto del modo HTTP. 0 elige uno libre.
cli-mcp-listening =
    Servidor MCP a la escucha: { $url }
    Token (Authorization: Bearer): { $token }
    Ctrl+C para detener.
cli-command-docs = Genera una documentación de API HTML estática y autónoma.
cli-docs-done = Documentación escrita en { $path } ({ $requests } solicitudes).
cli-command-schedule = Planifica ejecuciones de una colección, carpeta o automatización con el planificador del sistema.
cli-command-schedule-add = Añade una planificación y la registra en el sistema.
cli-command-schedule-list = Lista las planificaciones registradas.
cli-command-schedule-disable = Desactiva una planificación.
cli-command-schedule-enable = Reactiva una planificación.
cli-command-schedule-remove = Elimina una planificación y su tarea del sistema.
cli-command-schedule-runs = Lista los informes de una planificación.
cli-option-cron = Expresión cron de cinco campos: minuto hora día mes día-semana.
cli-option-every = Intervalo: 15m, 1h…
cli-option-id = Identificador de la planificación.
cli-option-report-dir = Carpeta donde se escriben los informes con fecha y hora.
cli-schedule-added = Planificación { $id } creada para { $target }.
cli-schedule-row = { $id } { $state } { $schedule } { $target }


# Servidor de mock (plan 55)
cli-command-mock = Sirve un mock local desde los ejemplos, las specs y las reglas de mock.
cli-option-mock-collection = Colección a servir: una carpeta o un nombre conocido.
cli-option-mock-port = Puerto del servidor de mock. 0 elige uno libre.
cli-option-mock-host = Interfaz de escucha. Por defecto 127.0.0.1 (solo local).
cli-option-mock-record = API real a la que reenviar: cada respuesta se registra como ejemplo.
cli-mock-listening = Servidor de mock escuchando en { $url } (puerto { $port }).
# plugins
cli-command-plugins = Gestiona los plugins WebAssembly.
cli-command-plugins-list = Lista los plugins instalados, sus accesos y su estado.
cli-command-plugins-install = Instala un plugin desde una carpeta o un archivo ZIP.
cli-command-plugins-remove = Desinstala un plugin y elimina sus datos.
cli-command-plugins-enable = Activa un plugin en todas partes o en una colección.
cli-command-plugins-disable = Desactiva un plugin en todas partes o en una colección.
cli-option-plugins-list-collection = Colección cuya activación mostrar.
cli-option-plugins-install-source = Carpeta del plugin, su plugin.yaml o un archivo ZIP.
cli-option-plugins-install-grant = Acceso concedido, tal como lo pide el plugin (network:host, files:carpeta, env:NOMBRE). Se puede repetir.
cli-option-plugins-remove-id = Identificador del plugin.
cli-option-plugins-enable-id = Identificador del plugin.
cli-option-plugins-disable-id = Identificador del plugin.
cli-option-plugins-enable-collection = Colección donde activarlo. Por defecto, en todas partes.
cli-option-plugins-disable-collection = Colección donde desactivarlo. Por defecto, en todas partes.
cli-plugins-empty = Ningún plugin instalado.
cli-plugin-asks = { $name } pide estos accesos:
cli-plugin-installed = { $name } instalado. Para activarlo en todas partes: ufetch plugins enable { $id }
cli-plugin-removed = Plugin { $id } desinstalado.
cli-plugin-enabled = Plugin { $id } activado.
cli-plugin-disabled = Plugin { $id } desactivado.
cli-plugin-state-everywhere = activo en todas partes
cli-plugin-state-collection = activo en la colección
cli-plugin-state-off = inactivo
# pruebas de carga
cli-command-load = Ejecuta una prueba de carga sobre una solicitud, una carpeta, una automatización o una URL.
cli-option-load-target = Solicitud, carpeta, automatización, archivo *.load.yaml o URL. Un informe JSON se vuelve a leer sin enviar nada.
cli-option-load-vus = Usuarios virtuales que trabajan al mismo tiempo.
cli-option-load-duration = Duración de la prueba: 30s, 5m, 1h.
cli-option-load-iterations = Número de pasadas completas del escenario, repartidas entre los usuarios virtuales.
cli-option-load-rate = Solicitudes que se inician por segundo, sean cuales sean los tiempos de respuesta.
cli-option-load-stage = Etapa de la rampa, como duración:objetivo (30s:50). Repítala para encadenar etapas. El objetivo es un número de usuarios virtuales, o una tasa con --rate.
cli-option-load-threads = Hilos de envío. Por defecto, uno por núcleo.
cli-option-load-max-error-rate = Tasa de fallos aceptada, en porcentaje. 0 por defecto.
cli-option-load-max-p50 = Latencia p50 aceptada, en milisegundos.
cli-option-load-max-p90 = Latencia p90 aceptada, en milisegundos.
cli-option-load-max-p99 = Latencia p99 aceptada, en milisegundos.
cli-option-load-min-rps = Tasa mínima aceptada, en solicitudes por segundo.
cli-option-load-label = Nombre de la versión medida (rama, etiqueta…), guardado en el informe.
cli-option-load-reporter-json-export = Archivo donde escribir el informe JSON.
cli-option-load-reporter-html-export = Archivo donde escribir el informe HTML.
cli-option-load-compare = Informe JSON con el que comparar el resultado. Una regresión hace fallar el comando.
cli-option-load-tolerance = Diferencia aceptada al comparar, en porcentaje.
cli-option-load-export-k6 = Escribe la prueba como script de k6 en este archivo, sin enviar nada.
cli-load-progress = { $seconds } s — { $requests } solicitudes, { $rps }/s, { $errors } fallos, { $active } activos
cli-load-done = { $seconds } s, { $vus } usuarios virtuales, { $iterations } pasadas, { $size } recibidos
cli-load-realtime = { $connections } conexiones abiertas, { $refused } rechazadas, { $lost } perdidas, { $rate } mensajes recibidos por segundo
cli-load-dropped = { $count } inicios descartados: todos los usuarios virtuales estaban ocupados. Aumente --vus para alcanzar la tasa pedida.
cli-load-breach = ✗ { $metric }: { $value } (límite { $limit })
cli-load-regressions = { $count ->
    [0] Ninguna regresión.
    [one] Una regresión.
   *[other] { $count } regresiones.
}

# Agente local de la versión web (plan 67)
cli-command-serve = Sirve la interfaz web en este ordenador, con todo lo que hace la aplicación de escritorio.
cli-option-serve-port = Puerto del agente. 0 elige uno libre.
cli-option-serve-allow-origin = Otra dirección web autorizada a usar el agente, como https://fetch.example.com. Repetible.
cli-option-serve-relay = Inicia en su lugar un relé de equipo: solo transmite peticiones HTTP, para los miembros con un token y hacia los hosts de --allowed-hosts.
cli-option-serve-host = Dirección en la que escucha el relé.
cli-option-serve-allowed-hosts = Host que el relé puede alcanzar: api.example.com, *.example.com o host:puerto. Repetible, o separados por comas.
cli-option-serve-tokens = Archivo de los miembros del equipo, uno por línea: un nombre, un espacio, un token de al menos 20 caracteres.
cli-serve-relay-listening = Relé en { $url }
cli-serve-relay-token = Dé a cada miembro el enlace { $url }/#relay=<token>. Ponga un proxy HTTPS delante del relé: los tokens y las peticiones pasan por él. Ctrl+C detiene el relé.
cli-serve-listening = Abra { $url }
cli-serve-token = Este enlace permite a una página actuar en su lugar, con sus archivos y sus secretos: no lo comparta. Ctrl+C detiene el agente.
