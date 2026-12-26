# Errores del núcleo: `error-<code>`, el código es estable (CoreError).
error-unknown = Error inesperado ({ $code }).
error-io = No se puede acceder a «{ $path }»: { $message }
error-file-not-utf8 = «{ $path }» no es texto UTF-8.
error-file-unsupported = «{ $path }» no es un tipo de archivo admitido por esta versión.
error-yaml-empty = El archivo está vacío.
error-yaml-syntax = YAML no válido en la línea { $line }, columna { $column }: { $message }
error-yaml-unsupported = YAML no admitido en la línea { $line } ({ $feature }): no se permiten anclas, alias, etiquetas ni documentos múltiples.
error-yaml-duplicate-key = La clave «{ $key }» aparece dos veces (línea { $line }).
error-format-missing-field = Falta el campo obligatorio «{ $field }».
error-format-invalid = El campo «{ $field }» no es válido: se esperaba { $expected }.
error-format-too-new = Este archivo usa el formato { $found }; esta versión de u-fetch admite hasta el formato { $supported }. Se abre en solo lectura.
error-order-invalid = Posición no válida en la lista.
error-command-argument-invalid = Valor no válido para «{ $name }»: { $reason }
error-window-open-failed = No se puede abrir una nueva ventana: { $reason }
error-settings-invalid = El ajuste «{ $path }» ({ $layer }) tiene un valor no válido «{ $value }»: se ignora.
error-settings-scope-forbidden = El ajuste «{ $path }» no se puede definir en el nivel { $layer }.
error-settings-scope-readonly = Los ajustes del nivel { $layer } no se pueden modificar aquí.
error-settings-file-invalid = El archivo de ajustes «{ $path }» no se puede leer: { $message }
error-settings-watch-failed = No se puede vigilar el archivo de ajustes: { $reason }
error-theme-extends-cycle = Unos esquemas de colores se extienden en bucle: { $chain }.
error-theme-not-found = Esquema de colores «{ $name }» no encontrado.
error-collection-not-found = No hay ninguna colección de u-fetch en «{ $path }» (falta ufetch.yaml).
error-collection-dir-not-empty = La carpeta «{ $path }» ya existe y no está vacía.
error-collection-unknown = Esta colección ya no está en la lista.
error-collection-duplicate-id = Esta colección ya está en la lista, en «{ $path }».
error-collection-id-mismatch = Esta carpeta contiene otra colección ({ $found }).
error-collection-local-state-tracked = El .gitignore de esta colección no ignora .ufetch/: el estado local podría acabar en git.
error-collection-in-parent-repo = Esta colección está dentro del repositorio git «{ $repo }».
error-git-not-found = Git no está instalado o no está en el PATH.
error-git-failed = Falló { $command }: { $message }
error-git-cancelled = Cancelado.
error-git-nothing-selected = Ninguna línea seleccionada.
error-git-partial-unsupported = Este archivo no se puede indexar parcialmente.
error-git-nothing-to-undo = No hay ninguna operación reciente que deshacer.
error-git-invalid-name = Nombre no válido: «{ $name }».
error-git-invalid-url = URL no válida: «{ $url }».
error-git-invalid-path = Ruta no válida: «{ $path }».
error-git-rebase-unknown-commit = El commit «{ $commit }» no está en el rango de rebase.
error-git-rebase-duplicate-commit = El commit «{ $commit }» aparece dos veces en el plan de rebase.
error-git-rebase-incomplete = El plan de rebase debe enumerar cada commit del rango una sola vez.
error-git-rebase-squash-first = El primer commit del plan no se puede fusionar (squash o fixup).
error-git-rebase-empty-message = El nuevo mensaje del commit «{ $commit }» está vacío.
error-git-rebase-in-progress = Ya hay otra operación de git en curso.
error-open-failed = No se pudo abrir el enlace: { $message }
error-db-failed = La base de datos local devolvió un error: { $reason }
error-db-too-new = La base de datos local viene de una versión más reciente de u-fetch (esquema { $found }, admitido { $supported }).
error-item-unknown = «{ $path }» ya no está en la colección.
error-item-parent-invalid = «{ $path }» no puede contener otros elementos.
error-item-move-invalid = «{ $path }» no se puede mover ahí.
error-http-timeout =
    { $received ->
        [0] La solicitud ha agotado el tiempo de espera.
        [one] La solicitud ha agotado el tiempo de espera. Se había recibido { $received } byte.
        [many] La solicitud ha agotado el tiempo de espera. Se habían recibido { $received } bytes.
        [other] La solicitud ha agotado el tiempo de espera. Se habían recibido { $received } bytes.
       *[none] La solicitud ha agotado el tiempo de espera.
    }
error-http-dns = No se pudo resolver el nombre del host.
error-http-connect = No se pudo conectar con el servidor.
error-http-tls = La conexión TLS ha fallado.
error-tls-expired = El certificado del servidor ha caducado.
error-tls-self-signed = El certificado del servidor es autofirmado o procede de una autoridad no aprobada. Añade su autoridad en Ajustes > Autoridades de certificación.
error-tls-unknown-ca = La autoridad que firmó el certificado del servidor es desconocida. Añádela en Ajustes > Autoridades de certificación.
error-tls-hostname = El certificado del servidor no corresponde al nombre de host solicitado.
error-tls-client-cert = El servidor rechazó la conexión por falta de un certificado de cliente válido.
error-tls-client-cert-invalid = No se puede usar el certificado de cliente: { $message }
error-tls-client-key-legacy = La clave privada del certificado de cliente usa un cifrado PEM antiguo. Conviértela con «openssl pkcs8 -topk8».
error-tls-ca-file = No se puede leer la autoridad de certificación «{ $path }»: { $message }
error-network-secret-missing = El secreto «{ $name }», necesario para el certificado de cliente o el proxy, no tiene valor.
error-http-cancelled = Se canceló la solicitud.
error-http-failed = La solicitud HTTP ha fallado: { $message }
error-http-too-many-redirects = Demasiadas redirecciones.
error-http-body-write = No se pudo guardar el cuerpo de la respuesta: { $message }
error-http-body-file = No se pudo leer el archivo «{ $path }»: { $message }
error-http-body-outside = El archivo «{ $path }» debe estar dentro de la colección.
error-http-url-missing = La URL de la solicitud está vacía.
error-http3-unsupported = HTTP/3 no admite esto: { $feature }. Elija otra versión de HTTP para esta petición.
error-vars-cycle = Ciclo de variables: «{ $name }» se referencia a sí misma en bucle (profundidad máxima alcanzada).
error-vars-override-invalid = Sobrescritura no válida «{ $value }»: se espera nombre=valor.
error-secret-missing = El secreto «{ $name }» no tiene valor para el entorno «{ $environment }».
error-secret-store-unavailable = El llavero del SO no está disponible; use UFETCH_VAR_* en su lugar.
error-secret-store-failed = El llavero del SO ha fallado: { $message }
error-environment-unknown = Entorno desconocido (id «{ $id }»).
error-environment-file-invalid = Este archivo no es un entorno: { $path }.
error-vars-scope-unknown = Ámbito de variables desconocido «{ $scope }».
error-secret-identity-invalid = Identidad age no válida: { $message }
error-secret-recipient-invalid = Clave pública age no válida: { $key }
error-secret-team-encrypt = No se pudieron cifrar los secretos de equipo: { $message }
error-secret-team-decrypt = No se pudieron descifrar los secretos de equipo: { $message }
error-secret-team-invalid = Archivo de secretos de equipo no válido: { $message }
error-secret-team-no-recipient = No hay ningún destinatario de secretos de equipo configurado (ver ufetch.yaml > recipients).
error-response-not-json = El cuerpo de la respuesta no es JSON válido: { $message }
error-response-jsonpath-invalid = Expresión JSONPath no válida: { $message }
error-response-table-not-array = JSONPath no selecciona un array de objetos.
error-response-expired = Esta respuesta ya no está disponible.
error-history-failed = Error de historial ({ $context }): { $message }
error-history-unknown = Esta entrada del historial ya no existe.
error-history-replay-mode = Modo de reproducción no admitido: { $mode }
error-cookie-invalid = Cookie no válida: { $message }
error-cookie-store-failed = No se pudieron guardar las cookies: { $message }
error-codegen-unknown = Generador de código desconocido: { $generator }
error-history-no-source = La solicitud de origen de esta entrada ya no está en la colección.
error-graphql-invalid = Variables GraphQL no válidas: { $message }
error-graphql-not-graphql = Esta solicitud no es una solicitud GraphQL.
error-graphql-introspection-invalid = La respuesta de introspección no es un esquema GraphQL: { $message }
error-graphql-introspection-failed = Falló la introspección: { $message }
error-graphql-schema-path = El archivo de esquema «{ $path }» debe estar dentro de la colección.
error-graphql-schema-read = No se puede leer el esquema «{ $path }»: { $message }
error-import-invalid = No se puede leer este archivo { $format }: { $message }
error-import-unknown-format = Formato no reconocido para «{ $name }» (compatibles: Postman, Insomnia, Bruno, Hoppscotch, Thunder Client, HTTPie, .http, OpenAPI, Swagger, WSDL, SoapUI, .proto, HAR, cURL, esquema GraphQL, RAML 1.0, Paw en JSON).
error-import-download-status = La descarga de { $url } falló (estado { $status }).
error-import-nothing-pending = Nada que importar: primero muestre una vista previa.
error-import-several = Este archivo contiene { $count } colecciones y aquí solo se espera una. Impórtelo en su lugar.
error-import-too-large = { $name } es demasiado grande para importarlo.
error-export-unknown-format = Formato de exportación desconocido: { $format }.
error-export-file-exists = { $path } ya existe. Elija otra carpeta.
error-script-skipped = La solicitud fue omitida por un script pre-request.
error-assertion-kind-unknown = Tipo de aserción desconocido: { $kind }.
error-snapshot-invalid = Archivo de snapshot no válido: { $path }.
error-run-data-format = Formato de datos no admitido: { $format } (se espera csv o json).
error-run-data-invalid = No se pudo leer el archivo de datos: { $message }.
error-run-plan-empty = Seleccione al menos una petición para ejecutar.
error-run-report-format = Formato de informe desconocido: { $format }.
error-run-report-failed = No se pudo generar el informe: { $message }.
error-run-unknown = Ejecución desconocida: { $id }.

## Autenticación avanzada (plan 28)
error-auth-config-missing = Autenticación: el campo «{ $field }» está vacío.
error-auth-hawk-algorithm = Algoritmo Hawk no compatible: { $algorithm } (se esperaba sha256).
error-auth-jwt-algorithm = Algoritmo JWT no compatible: { $algorithm }.
error-auth-jwt-key = No se puede leer la clave del JWT: { $message }
error-auth-jwt-payload = El contenido del JWT debe ser un objeto JSON: { $message }
error-auth-jwt-sign = No se pudo firmar el JWT: { $message }
error-auth-oauth1 = Falló la firma OAuth 1.
error-auth-oauth1-key = No se puede leer la clave privada OAuth 1.
error-auth-oauth1-method = Método de firma OAuth 1 no compatible.
error-auth-oauth1-rsa = Falló la firma RSA de OAuth 1.
error-auth-oauth2-grant = Flujo OAuth 2 no compatible: { $grant }.
error-auth-oauth2-token = La respuesta del servidor no contiene ningún token: { $message }
error-auth-oauth2-refused = El servidor rechazó la solicitud ({ $reason }). { $message }
error-auth-random = El sistema no pudo generar datos aleatorios.
error-auth-time = El reloj del sistema indica una fecha no válida.
error-auth-url-invalid = Dirección no válida: { $message }
error-oauth-token-crypto = No se puede descifrar el token guardado. Obtenga uno nuevo.
error-oauth-token-key = No se puede leer la clave que protege los tokens en el llavero del sistema.
error-oauth-token-needed = Esta petición necesita un token OAuth 2. Obtenga uno en su pestaña Auth.
error-oauth-token-status = El servidor de tokens respondió con el estado { $status }.
error-oauth-token-fixed = Esta petición no está configurada para obtener un token OAuth 2.
error-oauth-token-orphan = La configuración con la que se obtuvo este token cambió o ya no existe. Solo puede olvidarlo.
error-oauth-browser = No se pudo abrir el navegador: { $message }
error-oauth-cancelled = Inicio de sesión cancelado.
error-oauth-timeout = El inicio de sesión tardó demasiado. Inténtelo de nuevo.
error-oauth-redirect-state = La respuesta no corresponde a este inicio de sesión. Inténtelo de nuevo.
error-oauth-redirect-port = El puerto de redirección no está disponible: { $message }
error-oauth-redirect-local = La URI de redirección debe apuntar a este equipo, por ejemplo http://127.0.0.1:8080/callback: { $uri }
error-oauth-url-scheme = La dirección «{ $field }» debe empezar por http o https (se encontró { $scheme }).
error-oauth-revoke-failed = El servidor no revocó el token (estado { $status }).

## Automatizaciones (plan 31)
error-automation-request-missing = El paso «{ $step }» apunta a una petición que ya no existe.
error-automation-scripts-blocked = Esta solicitud tiene scripts, pero la colección no está aprobada. Apruébela para permitirlos.
error-automation-script-failed = Un script ha fallado: { $message }
error-automation-save-secret = «{ $name }» es un valor secreto. Marque esta variable como secreta en { $environment } para guardarla.
error-automation-save-no-environment = No se puede guardar «{ $name }»: no hay ningún entorno activo.
error-automation-running = Esta automatización ya se está ejecutando.
error-automation-expression-invalid = Esta expresión no es válida: { $expression } (carácter { $position }).
error-automation-extractor-incomplete = Paso «{ $step }»: el extractor necesita el campo «{ $field }».
error-automation-regex-invalid = Esta expresión regular no es válida: { $pattern }
error-automation-xpath-invalid = Este XPath no es válido: { $path }
error-automation-response-not-xml = La respuesta no es XML válido.
error-automation-empty = Esta automatización no tiene pasos. Añada uno para ejecutarla.
error-automation-step-id-invalid = «{ $step }» no es un identificador de paso válido. Use letras, cifras, «_» y «-».
error-automation-step-duplicate = Dos pasos tienen el identificador «{ $step }».
error-automation-step-form = El paso «{ $step }» debe tener una petición referenciada, su propia petición, un grupo de pasos, ramas condicionales o ramas paralelas.
error-automation-branch-form = La «branch» del paso «{ $step }» necesita, para cada rama, un único «when» o un «else: true» final.
error-automation-branch-empty = Una rama del paso «{ $step }» no tiene pasos. Añada uno.
error-automation-parallel-empty = El paso paralelo «{ $step }» no tiene ninguna rama. Añada una.
error-automation-parallel-branch-empty = Una rama del paso paralelo «{ $step }» no tiene pasos. Añada uno.
error-automation-flow-field = «{ $field }» no se aplica al paso ramificado «{ $step }». Configúrelo en sus pasos.
error-automation-join-orphan = «join» solo se aplica a un paso con ramas paralelas ({ $step }).
error-automation-loop-concurrency = La «concurrency» de «{ $step }» necesita un bucle sobre una lista o un número de veces, sin «breakWhen» ni «until», y al menos 1.
error-automation-override-orphan = El paso «{ $step }» modifica una petición sin hacer referencia a ninguna.
error-automation-extract-name = Paso «{ $step }»: «{ $name }» no se puede usar como nombre de salida.
error-automation-reauth-step = El paso «{ $step }» debe volver a conectarse con un paso anterior sin bucle, no con «{ $rerun }».
error-automation-reference-unknown = El paso «{ $step }» usa «{ $name }», que no existe.
error-automation-reference-later = El paso «{ $step }» usa «{ $name }», que procede de un paso posterior.
error-automation-value-missing = «{ $name }» todavía no tiene valor. Ejecute el paso que lo produce.
error-automation-step-unknown = El paso «{ $step }» no existe.
error-automation-input-missing = La entrada «{ $name }» necesita un valor.
error-automation-reauth-failed = No se pudo volver a conectar.
error-automation-status-refused = El servidor respondió con el estado { $status }.
error-automation-extract-missing = La respuesta no contiene «{ $name }».
error-automation-group-empty = El grupo «{ $step }» no tiene pasos. Añada uno.
error-automation-group-field = «{ $field }» no se aplica al grupo «{ $step }». Configúrelo en sus pasos.
error-automation-loop-form = El bucle de «{ $step }» debe tener un solo tipo: sobre una lista, un número de veces, mientras o hasta que.
error-automation-loop-unbounded = El bucle de «{ $step }» necesita un número máximo de iteraciones.
error-automation-loop-name = Paso «{ $step }»: «{ $name }» no puede nombrar el elemento de un bucle.
error-automation-loop-list = El bucle necesita una lista: un array, o valores separados por comas, sin variables.
error-automation-loop-file = «{ $file }» debe ser un archivo .csv o .json.
error-automation-loop-file-outside = «{ $file }» está fuera de la colección. Coloque este archivo en su carpeta.
error-automation-loop-file-missing = No se encuentra el archivo «{ $file }» en la colección.
error-automation-loop-file-array = «{ $file }» debe contener un array JSON.
error-automation-loop-file-invalid = No se puede leer «{ $file }»: { $message }
error-automation-loop-exhausted = El bucle de «{ $step }» alcanzó su máximo de { $max } iteraciones sin cumplir su condición.
error-automation-pagination-field = La paginación de «{ $step }» necesita el campo «{ $field }».
error-automation-pagination-unbounded = La paginación de «{ $step }» podría no detenerse nunca. Indique un número máximo de páginas, una condición de parada, o el número de elementos por página junto con los elementos que se acumulan.
error-automation-pagination-stuck = El servidor devuelve siempre la misma página siguiente a «{ $step }».
error-automation-pagination-url = La dirección de la página siguiente no es válida: { $url }
error-automation-pagination-origin = La página siguiente está en otro servidor ({ $url }). No se ha solicitado, para no enviarle la autenticación.
error-automation-output-from = El contenido del archivo «{ $file }» no existe. Use los elementos acumulados, el body o un valor extraído de un paso.
error-automation-output-file = «{ $file }» no es un nombre de archivo válido.
error-automation-output-format = Elija el formato del archivo «{ $file }».
error-automation-output-separator = El separador del archivo «{ $file }» debe ser un solo carácter.
error-automation-output-append = No se puede añadir contenido a un archivo JSON. Use JSON Lines para «{ $file }».
error-automation-output-per-page = «{ $file }» solo se puede escribir página por página en un paso paginado.
error-automation-output-duplicate = El archivo «{ $file }» se escribe dos veces.
error-automation-output-incomplete = El paso «{ $step }» no terminó: este archivo no se ha escrito.
error-automation-output-outside = «{ $file }» está fuera de la colección. Apruebe la colección para escribir ahí.
error-automation-output-protected = «{ $file }» está en una carpeta protegida.
error-automation-output-write = No se pudo escribir «{ $file }»: { $message }
error-automation-output-secret = «{ $name }» es un valor secreto y no puede formar parte de un nombre de archivo.
error-automation-resume-lost = El principio del archivo «{ $file }» ha desaparecido. Ejecute la automatización desde el principio.
error-automation-resume-changed = La automatización, sus entradas o el entorno han cambiado desde la interrupción. Ejecútela desde el principio.
error-automation-resume-none = Esta ejecución no se podrá reanudar.

# CLI
error-cli-profile-invalid = El perfil { $file } no se puede leer: { $message }
error-cli-profile-command =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    }: el comando «{ $value }» no existe.
error-cli-profile-other-command =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    }: este perfil es para { $command }, no para { $wanted }.
error-cli-profile-key-elsewhere =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    }: «{ $key }» es una opción de { $command }, no de { $wanted }.
error-cli-profile-key-unknown =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    }: opción desconocida «{ $key }».{ $suggestion ->
        [none] { "" }
       *[other] { " " }¿Quiso decir «{ $suggestion }»?
    }
error-cli-profile-type =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    }: «{ $key }» debe ser { $expected ->
        [boolean] true o false
        [object] un objeto: nombre: valor
        [list] una lista
       *[other] un texto
    }.
error-cli-profile-value =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    }: valor no válido para «{ $key }»: { $value }.{ $allowed ->
        [none] { "" }
       *[other] { " " }Valores posibles: { $allowed }.
    }
error-cli-profile-secret =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    }: «{ $key }» parece contener un secreto. Un perfil no debe contenerlo: use env-var-from-env o una variable secreta.
error-cli-option-unknown =
    Opción desconocida { $option }.{ $suggestion ->
        [none] { "" }
       *[other] { " " }¿Quiso decir «{ $suggestion }»?
    }
error-cli-value-invalid =
    Valor no válido para { $option }: «{ $value }».{ $allowed ->
        [none] { "" }
       *[other] { " " }Valores posibles: { $allowed }.
    }
error-cli-argument-missing = Falta: { $option }.
error-cli-option-conflict = { $option } no se puede usar con { $other }.
error-cli-command-unknown =
    Comando desconocido «{ $command }».{ $suggestion ->
        [none] { "" }
       *[other] { " " }¿Quiso decir «{ $suggestion }»?
    }
error-cli-command-missing = Indique un comando. Use --help para verlos.
error-cli-usage = El comando no se puede leer: { $message }
error-cli-configure-command = Indique el comando del perfil con --command.
error-cli-collection-ambiguous = Varias colecciones se llaman «{ $name }». Use la ruta de la carpeta.
error-cli-not-a-collection = { $path } no está en una colección.
error-cli-target-unknown =
    «{ $target }» no es ni un archivo ni una colección conocida.{ $suggestion ->
        [none] { "" }
       *[other] { " " }¿Quiso decir «{ $suggestion }»?
    }
error-cli-variable-missing = La variable del sistema { $name } no está definida.
error-cli-nothing-to-run = No hay ninguna solicitud que ejecutar en { $target }.
error-cli-automation-only = { $option } solo sirve para las automatizaciones.
error-cli-requests-only = { $option } no se puede usar con una automatización.
error-cli-output-none = Esta automatización no escribe ningún archivo: --output no tiene nada que sustituir.
error-cli-request-unknown =
    Solicitud «{ $request }» no encontrada en la colección.{ $suggestion ->
        [none] { "" }
       *[other] { " " }¿Quiso decir «{ $suggestion }»?
    }
error-cli-request-ambiguous = Varias solicitudes se llaman «{ $name }»: { $first }, { $second }… Use una de estas rutas.
error-cli-convert-strict = No se escribió nada: { $count } diferencias con el original.
error-cli-convert-same = Esta colección ya está en el formato de u-fetch.
error-cli-export-environment = Un entorno solo se exporta por separado para Postman, no para { $format }. Exporte la colección completa.
error-cli-setting-unknown =
    Ajuste desconocido «{ $key }».{ $suggestion ->
        [none] { "" }
       *[other] { " " }¿Quiso decir «{ $suggestion }»?
    }
error-cli-editor-failed = No se pudo usar el editor { $editor }: { $message }
error-cli-collection-unpushed = { $name } tiene trabajo sin enviar. Envíelo o elimine la carpeta usted mismo: { $path }
error-cli-environment-missing = Ningún entorno está activo. Elija uno con --environment.
error-cli-secret-empty = El valor de { $name } está vacío.
error-cli-secret-undeclared = { $name } no es una variable secreta de { $file }. Declárela allí con secret: true.
error-merge-not-conflicted = «{ $path }» ya no está en conflicto.
error-merge-unresolved = Conflicto aún por resolver: { $path }
error-merge-markers = «{ $path }» todavía contiene marcadores de conflicto (<<<<<<< y >>>>>>>).
error-merge-driver-not-found = No se encuentra el comando ufetch, ni junto a la aplicación ni en el PATH.
error-version-not-found = «{ $path }» no existe en esta versión.
error-replace-regex-invalid = Expresión regular no válida: { $message }
error-replace-stale = Este archivo cambió desde la vista previa: { $path }. Vuelve a previsualizar.
error-replace-plan-unknown = Esta vista previa de sustitución ya no es válida. Vuelve a previsualizar.
error-replace-nothing-pending = No hay ninguna sustitución que deshacer.
error-theme-builtin-readonly = El esquema de colores integrado «{ $name }» no se puede modificar ni eliminar.
error-theme-invalid-id = Identificador de esquema de colores no válido «{ $name }» (solo letras, cifras, - y _).
error-theme-vscode-invalid = No se pudo leer el tema de VS Code: { $message }.
error-themes-watch-failed = No se puede vigilar la carpeta de temas: { $reason }.

## Comparación de respuestas y matriz (plan 39)
error-response-diff-xml = XML no válido para la comparación: { $message }
error-response-diff-xml-dtd = No se acepta una DTD al comparar respuestas XML.
error-response-diff-xml-entity = Entidad XML desconocida: { $name }.
error-response-diff-ignore = Expresión JSONPath que ignorar no válida: { $expression } ({ $message }).
error-response-diff-no-body = No se guardó el cuerpo de esta entrada del historial.
error-matrix-no-environment = Seleccione al menos un entorno.
error-git-secret-scan = Commit bloqueado: se encontraron { $count } secreto(s) potencial(es). Revíselos o añádalos a la lista de permitidos.
error-secret-scan-stale = El archivo cambió desde el análisis. Vuelva a analizarlo.
error-secret-scan-fingerprint-invalid = Huella no válida: se espera un SHA-256 hexadecimal.
error-secret-scan-convert-failed = El archivo ya no sería válido tras la conversión.
error-secret-scan-path-invalid = La ruta está fuera de la colección.

# watch (plan 40)
error-watch-no-triggers = El modo watch no tiene ningún disparador: vigile la colección, una ruta o elija un intervalo.
error-watch-interval-zero = El intervalo del modo watch debe ser mayor que cero.
error-watch-target-unknown = No se encuentra el objetivo del modo watch: { $target }.
error-watch-target-kind = { $target } no es un objetivo de tipo { $kind }.
error-watch-path-missing = La ruta que vigilar no existe: { $path }.
error-watch-failed = No se pudieron vigilar los archivos: { $reason }
error-cli-watch-option = { $option } no es compatible con --watch.
error-cli-watch-required = --watch-path e --interval requieren --watch.

# temps réel (plans 41 à 44)
error-realtime-protocol = El servidor envió algo que el protocolo no permite: { $message }
error-realtime-lost = Se cortó la conexión: { $message }
error-realtime-refused = El servidor rechazó la conexión (estado { $status }).
error-realtime-auth-unsupported = Esta autenticación no está disponible para este protocolo.
error-realtime-not-open = La conexión no está abierta.
error-realtime-timeout = No llegó a tiempo nada de lo esperado.
error-realtime-too-large = Un mensaje supera el límite de { $limit } bytes.
error-realtime-message-unsupported = Esta conexión no puede enviar este tipo de mensaje.
error-realtime-binary-invalid = El contenido binario no es base64 ni hexadecimal válido.
error-request-cancelled = La petición se canceló.
error-sse-not-a-stream = La respuesta no es un flujo de eventos (text/event-stream).
error-sio-refused = El servidor rechazó el namespace { $namespace }: { $message }
error-url-invalid = URL no válida: { $url }
error-proxy-unsupported = Este proxy no es compatible con este protocolo: { $url }
error-proxy-refused = El proxy rechazó la conexión (estado { $status }).
error-realtime-message-unknown = Esta petición no tiene ningún mensaje llamado «{ $name }».
error-sio-version = La versión { $version } de Socket.IO no es compatible.
error-realtime-session-unknown = Esta sesión archivada ya no existe.
error-export-format-unknown = Formato de exportación desconocido: { $format }.
error-realtime-replay-incomplete = Esta sesión no se puede reproducir: algunos de sus mensajes están ocultos o no se guardaron.
error-automation-action-form = Una acción de paso tiene una sola clave entre message, send, emit, expect, wait y close, y solo en una conexión en tiempo real (paso { $step }).
error-automation-connection-missing = Paso { $step }: ninguna conexión abierta se llama «{ $name }».
error-realtime-reply-unexpected = La respuesta no coincide con lo esperado.
error-graphql-ws-refused = El servidor rechazó la conexión de las suscripciones (código { $code }): { $reason }
error-graphql-ws-no-ack = El servidor no aceptó la conexión en 10 segundos (ningún connection_ack).
error-graphql-schema-missing = La validación de respuestas necesita un archivo de esquema (schema).
error-automation-pagination-relay = Paso { $step }: la paginación relay necesita una petición GraphQL.
error-codegen-graphql-ws = La generación de código no existe para una suscripción GraphQL por WebSocket.
error-xml-invalid = El XML no se puede leer, línea { $line }, columna { $column }: { $message }
error-xml-too-large = El documento XML supera los { $max } bytes.
error-xml-too-deep = El documento XML tiene más de { $max } niveles anidados.
error-xml-dtd-forbidden = Las DTD se rechazan: pueden leer archivos y agotar la memoria.
error-xml-entity-unknown = Entidad XML desconocida: { $name }.
error-soap-wsdl-missing = El WSDL { $path } no se encuentra en la colección.
error-soap-wsdl-invalid = { $path } no es un WSDL.
error-soap-operation-missing = El WSDL no tiene la operación «{ $name }» para este servicio y puerto.
error-soap-operation-none = Elija primero un WSDL y una operación.
error-soap-attachment-too-large = El adjunto { $path } es demasiado grande para enviarse (64 MB como máximo).
error-soap-envelope-invalid = Este texto no es un sobre SOAP: no se pueden añadir las cabeceras de seguridad y direccionamiento.
error-soap-security-material = No se puede leer el archivo WS-Security { $path }: { $message }.
error-soap-security-key-invalid = La clave privada WS-Security no es una clave RSA PEM válida: { $message }.
error-soap-security-certificate-invalid = El certificado X.509 WS-Security no es válido: { $message }.
error-soap-security-sign = No se pudo producir la firma XML-DSig: { $message }.
error-soap-security-verify = La firma XML-DSig o su resumen no son válidos: { $message }.
error-soap-security-encrypt = No se pudo producir el cifrado XML-Enc: { $message }.
error-soap-security-decrypt = Falló el descifrado XML-Enc: { $message }.
error-soap-security-saml-sign-key = Para firmar la aserción SAML, añada un bloque signature con una clave privada y un certificado.
error-soap-not-envelope = Se espera aquí un sobre SOAP de la versión elegida.
error-soap-body-missing = El sobre no tiene Body.
error-soap-element-missing = Falta «{ $expected }».
error-soap-element-order = Se espera «{ $expected }» antes de este elemento.
error-soap-element-unexpected = Este elemento no se admite aquí.
error-soap-element-unknown = El esquema no define este elemento.
error-soap-nil = Este elemento no puede ser nil, o debe estar vacío si lo es.
error-soap-text-unexpected = No se admite texto aquí.
error-soap-type-abstract = Este tipo es abstracto: elija una de sus variantes con xsi:type.
error-soap-attribute-missing = Falta el atributo «{ $name }».
error-soap-attribute-unknown = El esquema no define el atributo «{ $name }».
error-soap-value-type = «{ $value }» no es un { $type } válido.
error-soap-value-enumeration = «{ $value }» no está entre: { $expected }.
error-soap-value-pattern = «{ $value }» no corresponde a { $expected }.
error-soap-value-length = «{ $value }» no tiene la longitud esperada ({ $expected }).
error-soap-value-range = «{ $value }» está fuera de los límites ({ $expected }).
error-soap-value-digits = «{ $value }» tiene demasiados dígitos ({ $expected }).
error-automation-pagination-soap = Paso { $step }: una petición SOAP se pagina por página, offset o cursor.
error-automation-pagination-element = Paso { $step }: el sobre no tiene un elemento «{ $name }» para recibir la página.
error-import-soapui-encrypted = Este proyecto de SoapUI está cifrado. Guárdelo sin contraseña y vuelva a importarlo.
error-soap-not-soap = Este archivo no es una solicitud SOAP.
error-grpc-proto-missing = No se encuentra el archivo { $path } en la colección.
error-grpc-proto-invalid = No se puede leer el archivo .proto: { $message }
error-grpc-service-unknown = El esquema no tiene el servicio «{ $service }».
error-grpc-method-unknown = El servicio { $service } no tiene el método «{ $method }».
error-grpc-message-invalid = El mensaje no corresponde al esquema: { $message }
error-grpc-response-invalid = La respuesta no corresponde al esquema: { $message }
error-grpc-reflection-failed = El servidor no dio su esquema: { $message }
error-grpc-reflection-unavailable = Este servidor no ofrece server reflection: indique un archivo .proto.
error-grpc-reflection-none = Pida primero el esquema al servidor.
error-grpc-not-grpc = El servidor respondió con el estado HTTP { $status }, no con gRPC.
error-grpc-metadata-invalid = El metadato «{ $name }» no es válido. Su valor debe ser ASCII, y en Base64 si el nombre termina en -bin.
error-grpc-stream-ended = El envío ha terminado para esta llamada.
error-grpc-schema-write = No se pudo escribir el esquema en { $path }: { $message }

## MQTT (plan 48)
error-mqtt-refused = El broker rechazó la conexión: { $reason } (código { $code }).
error-mqtt-topic-invalid = El topic «{ $topic }» no es válido aquí.
error-mqtt-qos-invalid = { $qos } no es una calidad de servicio: 0, 1 o 2.
error-mqtt-broker-invalid = La dirección del broker debe empezar por mqtt://, mqtts://, ws:// o wss://: { $url }
error-mqtt-inflight = Demasiados mensajes esperan la confirmación del broker.

## MCP (plan 51)
error-mcp-untrusted = Apruebe esta colección para iniciar un servidor MCP: el archivo elige el programa que se ejecuta.
error-mcp-command-missing = Indique el comando que inicia el servidor MCP.
error-mcp-spawn = No se pudo iniciar «{ $command }»: { $message }
error-mcp-exited = El servidor MCP se detuvo (código { $code }). Su salida de error está en los mensajes.
error-mcp-initialize = No se pudo establecer la conexión MCP: { $message }
error-mcp-arguments-invalid = Los argumentos de la llamada «{ $name }» no son JSON válido: { $message }
error-mcp-message-invalid = El mensaje debe ser un objeto JSON con una clave «method».
error-graphql-type-unknown = El esquema no tiene el tipo «{ $name }».
error-mcp-arguments = Argumentos no válidos: { $message }
error-mcp-collection-unknown = Colección «{ $collection }» desconocida. Colecciones conocidas: { $known }.
error-mcp-confirm-refused = El usuario ha rechazado esta acción.
error-mcp-confirm-unavailable = «{ $tool }» necesita el permiso del usuario y este cliente no puede pedirlo. El usuario puede autorizarlo en la sección «mcp» de ufetch.yaml.
error-mcp-connection-limit = Como máximo { $max } conexiones abiertas. Cierre una primero.
error-mcp-connection-unknown = Conexión desconocida: { $id }
error-mcp-environment-forbidden = El entorno «{ $name }» está cerrado a los agentes. Entornos permitidos: { $allowed }.
error-mcp-host-forbidden = Una petición de un agente no puede llegar a «{ $host }». Hosts permitidos: los de los entornos, localhost y «mcp.allowedHosts» en ufetch.yaml.
error-mcp-language-unknown = Lenguaje «{ $language }» desconocido. Disponibles: { $known }.
error-mcp-method-forbidden = Este entorno es de solo lectura para los agentes: { $method } se rechaza.
error-mcp-mode = «{ $tool }» necesita el modo «{ $mode }».
error-mcp-not-sendable = { $path } no se envía por sí solo. Use realtime_connect.
error-mcp-override-field = Un agente no puede cambiar el campo «{ $field }».
error-mcp-port = No se puede abrir el puerto { $port }: { $message }
error-mcp-program-forbidden = Un agente no puede iniciar un programa local.
error-mcp-resource-unknown = Recurso desconocido: { $uri }
error-mcp-run-unknown = Ejecución desconocida: { $id }
error-mcp-server-failed = El servidor MCP ha fallado: { $message }
error-mcp-soap-invalid = El sobre no respeta el esquema: { $message }
error-mcp-tool-unknown = Herramienta desconocida: { $name }
error-mcp-variable-secret = «{ $name }» es secreta: solo el usuario puede cambiarla.
error-stomp-refused = El broker STOMP lo rechazó: { $message }
error-stomp-not-subscribed = No hay ninguna suscripción activa a «{ $destination }».
error-stomp-ack-unknown = El mensaje { $message } no espera confirmación.
error-stomp-destination-missing = Este mensaje no tiene destino STOMP.
error-codegen-stomp = No se genera código para una conexión STOMP.
error-spec-not-linked = No hay ninguna especificación vinculada aquí.
error-spec-not-openapi = { $path } no es un documento OpenAPI 3: solo OpenAPI se puede sincronizar.
error-spec-path = { $path } no es una ruta de especificación: use un archivo .yaml o .json de la colección.
error-contract-spec-missing = Ninguna especificación está vinculada a esta solicitud (operación { $operation }).
error-contract-operation-missing = La operación «{ $operation }» no está en la especificación OpenAPI vinculada.
error-graphql-schema-invalid = Esquema GraphQL inválido: { $message }
error-schedule-cron-invalid = Expresión cron inválida: { $field }.
error-schedule-cron-windows-unsupported = Esta expresión cron no se puede expresar como desencadenador del Programador de tareas de Windows.
error-schedule-every-invalid = Intervalo inválido: { $value }.
error-schedule-os-failed = El planificador del sistema falló: { $command }: { $message }
error-schedule-os-unsupported = El planificador del sistema no está soportado en esta plataforma.
error-schedule-unknown = Planificación desconocida: { $id }.
error-schedule-needs-when = Indique --cron o --every.
error-mock-rule-invalid = Regla de mock inválida en { $path }: { $message }
error-mock-record-failed = Falló la grabación desde la API real: { $message }
error-mock-bind-failed = No se puede escuchar en { $address }: { $message }
error-mock-graphql-schema = Esquema GraphQL inválido: { $message }
error-mock-not-found = Ninguna ruta de mock coincide con esta solicitud.
error-mock-example-unknown = Ningún ejemplo llamado «{ $example }».
error-mock-chaos = Fallo simulado (caos).
error-mock-soap-operation-unknown = Ninguna operación SOAP coincide con el sobre.
error-assistant-disabled = El asistente está desactivado. Actívalo en Ajustes → Asistente.
error-assistant-model-missing = Elige un modelo en los ajustes del asistente.
error-assistant-llm-invalid = El servicio del modelo respondió HTTP { $status } sin una respuesta LLM legible.
error-assistant-llm-error = La llamada al modelo falló (HTTP { $status }): { $message }.
error-assistant-arguments = El modelo dio argumentos de herramienta no válidos: { $message }.
error-assistant-path-invalid = El asistente no puede proponer esta ruta: { $path }.
error-assistant-content-invalid = La propuesta del asistente no tiene contenido válido para { $path }.
error-assistant-write-tool = El asistente nunca llama a una herramienta de escritura: usa propose_change.
error-assistant-confirm-required = La herramienta { $tool } necesita tu confirmación en u-fetch; el asistente no puede llamarla aquí.
error-proxy-start-failed = No se pudo iniciar el proxy de captura: { $message }
error-proxy-bind-failed = No se puede escuchar en { $address }: { $message }. Cambia el puerto en los ajustes.
error-proxy-ca-invalid = La autoridad de certificación del proxy no se puede usar: { $message }
error-proxy-ca-store = No se pudo modificar el almacén de certificados del sistema: { $message }
error-proxy-capture-unknown = Este intercambio ya no está en la captura.
error-proxy-request-truncated = El body enviado a { $url } supera el tamaño registrado: la petición importada estaría incompleta. Aumenta el tamaño máximo en los ajustes y vuelve a capturar.
error-plugin-permission-invalid = Permiso de plugin desconocido: { $permission }. Se espera: network:host, files:carpeta o env:NOMBRE.
error-plugin-manifest-invalid = Este plugin no se puede instalar: { $message }
error-plugin-permission-denied = El plugin «{ $plugin }» necesita un acceso que no está concedido: { $permission }
error-plugin-load-failed = El plugin «{ $plugin }» no se puede cargar: { $message }
error-plugin-fuel-exhausted = El plugin «{ $plugin }» se ha detenido: calcula durante demasiado tiempo.
error-plugin-memory-limit = El plugin «{ $plugin }» se ha detenido: pide demasiada memoria.
error-plugin-timeout = El plugin «{ $plugin }» se ha detenido: no responde.
error-plugin-failed = El plugin «{ $plugin }» ha fallado: { $message }
error-plugin-invalid-input = El plugin «{ $plugin }» rechaza estos datos: { $message }
error-plugin-access-denied = El plugin «{ $plugin }» intentó un acceso no concedido: { $message }
error-plugin-not-found = El plugin «{ $plugin }» no está instalado.
error-plugin-disabled = El plugin «{ $plugin }» está instalado pero no activo en esta colección.
error-plugin-nothing-pending = Elija primero un plugin para instalar.
error-vars-function-invalid = La llamada «{ $call }» está mal escrita: { $message }
error-load-invalid = Prueba de carga no válida: revise «{ $field }».
error-load-scenario-empty = «{ $scenario }» no contiene nada que enviar.
error-load-protocol-unsupported = Las pruebas de carga no admiten este tipo de solicitud: «{ $name }».
error-load-k6-unsupported = Esta prueba no se puede escribir como script de k6 ({ $feature }).
error-load-report-invalid = Este archivo no es un informe de prueba de carga: { $message }
error-load-report-unknown = Este informe de prueba de carga ya no existe.
error-load-threads = No se pueden iniciar los hilos de envío: { $message }
error-load-aborted = Sin respuesta antes del final de la prueba
error-load-other = Otros fallos
error-load-disconnected = Conexión perdida
error-load-response-too-large = Respuesta demasiado grande para comprobarla
error-agent-start-failed = No se puede iniciar el agente en el puerto { $port }: { $message }
error-command-unknown = Comando desconocido: { $name }
error-agent-lost = El agente ya no está conectado.
error-browser-unsupported = Un navegador no permite «{ $feature }». Use el agente local («ufetch serve») o la aplicación de escritorio.
error-browser-blocked = El navegador bloqueó el envío a { $url }: no se puede acceder al servidor, o este no autoriza esta página (CORS). El agente local («ufetch serve») no tiene este límite.
error-browser-redirect = { $url } redirige, y un navegador no muestra la respuesta de una redirección que no se sigue. Use el agente local o la aplicación de escritorio.
error-browser-header = Un navegador no envía el encabezado «{ $name }» al abrir un WebSocket. Use el agente local o la aplicación de escritorio.
error-secret-vault-locked = El almacén de secretos de este navegador está bloqueado.

# Relé de equipo (plan 67)
error-relay-refused = El relé rechazó este token. Pida un nuevo enlace a su equipo.
error-relay-host-refused = El relé no autoriza el host { $host }. Quien lo gestiona puede añadirlo a --allowed-hosts.
error-relay-hosts-missing = Un relé necesita la lista de hosts que puede alcanzar: --allowed-hosts api.example.com
error-relay-host-invalid = «{ $host }» no es un host. Se espera: api.example.com, *.example.com o host:puerto.
error-relay-tokens-missing = Un relé necesita el archivo de los miembros con sus tokens: --tokens miembros.txt
error-relay-tokens-invalid = Archivo de tokens, línea { $line }: { $reason }
error-relay-tokens-unreadable = No se puede leer el archivo de tokens { $path }: { $message }
error-relay-lost = El relé { $url } no responde.
error-path-not-absolute = Escriba la ruta completa de la carpeta: { $path } es relativa.
error-path-not-found = La carpeta { $path } no existe.
error-path-secret = { $path } contiene una clave privada: nunca se copia en una colección.
error-path-unknown = El sistema no indica la ubicación de { $path }. Use «Examinar» o escriba su ruta.
error-path-too-large = { $path } es demasiado grande para soltarlo aquí (32 MB como máximo). Use «Examinar» o cópielo en la carpeta de la colección.
error-settings-host-missing = Escriba un host.
error-settings-host-invalid = «{ $value }» no es un host. Escriba solo su nombre, sin https:// ni ruta.
error-settings-address-invalid = «{ $value }» no es una dirección IP, por ejemplo 10.0.0.5.
error-settings-header-invalid = «{ $value }» no es un nombre de encabezado: letras, cifras y guiones, sin espacios.
error-settings-file-missing = Elija un archivo.
error-settings-list-invalid = Lista JSON no válida.
error-response-too-large-to-copy = Esta respuesta es demasiado grande para el portapapeles (32 MB como máximo). Guárdela en su lugar.
error-note-empty = Una nota necesita texto.
error-page-address-local = Rechazado: una página pública no puede hacer que se contacte { $url }, una dirección de este equipo o de la red local.
error-page-host-unknown = No se encontró ninguna dirección para { $host }.
error-page-redirects = Demasiadas redirecciones.
error-page-timeout = Se agotó el tiempo concedido a la vista previa.
error-page-too-large = Más de { $max } MB.
error-page-status = El servidor respondió { $status }.
error-page-wrong-type = El servidor respondió con otro contenido: { $type }.
error-page-unreadable = Esta página no se puede leer.
error-git-sign-in-needed = El servidor no dejó entrar a git: no se aceptó ninguna clave ni cuenta. Vuelva a intentarlo para responder a sus preguntas. { $message }
error-git-host-changed = La clave de este servidor ya no es la que aceptó. Otro servidor puede estar suplantándolo, así que no se envió nada. Pregunte a su administrador. Si el cambio es esperado, quite la clave antigua con «ssh-keygen -R» y vuelva a intentarlo. { $message }
error-http-interrupted = La conexión se interrumpió antes del final de la respuesta.
error-http-resume-refused = El servidor rechazó enviar el resto (estado { $status }). Se conserva lo recibido.
error-response-gone = Esta respuesta ya no se conserva: vuelva a enviar la solicitud.
error-response-incomplete = La respuesta está incompleta: no se ejecutaron ni scripts ni pruebas.
error-response-saved-unread = La respuesta se escribió directamente en un archivo: los scripts y las pruebas se ejecutaron sin su cuerpo.
error-response-too-large = La respuesta supera los 32 MB: los scripts y las pruebas se ejecutaron sin su cuerpo.
error-desktop-only = Este elemento solo se envía desde la aplicación de escritorio.
error-desktop-only-auth = La autenticación «{ $type }» solo está en la aplicación de escritorio: la petición no se envía sin ella.
error-feedback-unreachable = No se puede contactar con el servidor de comentarios. Su texto se conserva: vuelva a enviarlo más tarde.
error-feedback-wait = Demasiados comentarios enviados desde aquí. Su texto se conserva: inténtelo de nuevo en { $minutes } min.
error-feedback-already-received = Este texto ya se ha recibido.
error-feedback-email = Esta dirección de correo no es válida.
error-feedback-refused = El servidor rechazó estos comentarios ({ $reason }). Su texto se conserva.
