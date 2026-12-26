# Administration du site (plan 80)
admin-title = Administración de u-fetch
admin-email = Correo electrónico
admin-password = Contraseña
admin-code = Código de su aplicación de autenticación, o código de recuperación
admin-login = Iniciar sesión
admin-logout = Cerrar sesión
admin-logout-all = Cerrar todas las sesiones
admin-dashboard = Panel
admin-feedback = Comentarios
admin-audit = Registro de actividad
admin-cancel = Cancelar
admin-back = Volver a la lista

# Tableau de bord
admin-period = Período
admin-days = { $count } días
admin-from = Desde
admin-to = Hasta
admin-date = Fecha
admin-table = Valores en una tabla
admin-total-views = Páginas vistas
admin-total-visitors = Visitantes de cada día, sumados
admin-total-downloads = Descargas
admin-total-openApp = Clics en «Abrir la aplicación web»
admin-total-feedback = Comentarios recibidos
admin-before = Período anterior: { $count }
admin-estimates = Estas cifras son estimaciones: se descartan los robots, las descargas reanudadas y los navegadores que rechazan el seguimiento, y no se cuentan los paquetes obtenidos en GitHub o con un gestor.
admin-visits = Visitas al sitio
admin-weekly = Comentarios por semana
admin-split-feedback-kind = Comentarios por tipo
admin-split-feedback-status = Comentarios por estado
admin-split-page = Páginas más leídas
admin-split-referrer = Sitio de origen
admin-split-language = Idiomas de los visitantes
admin-split-browser = Navegadores
admin-split-system = Sistemas de los visitantes
admin-split-download-version = Descargas por versión
admin-split-download-system = Descargas por sistema
admin-split-download-kind = Descargas por tipo de paquete
admin-other = Otro
admin-nothing = Nada en este período.
admin-each-download = Cada descarga
admin-file = Archivo
admin-package = Paquete

# Tri des feedbacks
admin-search = Buscar
admin-all = Todos
admin-reset = Quitar los filtros
admin-kind = Tipo
admin-status = Estado
admin-version = Versión
admin-system = Sistema
admin-language = Idioma
admin-found = { $count ->
    [one] { $count } comentario
   *[other] { $count } comentarios
}
admin-chosen = { $count } seleccionados
admin-choose = Seleccionar { $ticket }
admin-choose-all = Seleccionar toda la página
admin-newest-first = Fecha, primero los más recientes
admin-oldest-first = Fecha, primero los más antiguos
admin-pages = Páginas
admin-page = Página { $page } de { $pages }
admin-previous = Anterior
admin-next = Siguiente
admin-export = Exportar en { $format }
admin-export-text = El archivo contiene los { $count } comentarios de esta lista, con los correos.
admin-delete = Eliminar
admin-delete-text = { $count ->
    [one] Este comentario se eliminará para siempre.
   *[other] Estos { $count } comentarios se eliminarán para siempre.
}
admin-status-new = Nuevo
admin-status-todo = Por tratar
admin-status-in-progress = En curso
admin-status-done = Hecho
admin-status-rejected = Rechazado
admin-status-not-planned = No planificado
admin-status-undecided = Sin decidir
admin-status-maybe = Quizás
admin-status-duplicate = Duplicado
admin-new-status = Nuevo estado
admin-original = Número del original
admin-duplicates = Duplicados
admin-apply = Aplicar
admin-facts = Detalles
admin-ticket = Número
admin-received = Recibido
admin-closed = Cerrado
admin-source = Enviado desde
admin-source-desktop = Aplicación de escritorio
admin-source-web = Aplicación web
admin-source-site = Sitio
admin-sort = Clasificación
admin-note = Nota interna
admin-save-note = Guardar la nota
admin-history = Cambios de estado

# Journal
admin-action = Acción
admin-detail = Detalle
admin-action-login = Inicio de sesión
admin-action-login-failed = Inicio de sesión rechazado
admin-action-recovery-code = Código de recuperación usado
admin-action-logout = Cierre de sesión
admin-action-logout-all = Cierre de todas las sesiones
admin-action-update = Comentarios modificados
admin-action-delete = Comentarios eliminados
admin-action-export = Comentarios exportados

# Refus du serveur
admin-error-login = Correo, contraseña o código rechazado.
admin-error-password = Contraseña rechazada.
admin-error-session = Su sesión ha terminado. Inicie sesión de nuevo.
admin-error-too-many = Demasiados intentos. Vuelva a intentarlo en { $seconds } s.
admin-error-original = Este número no es el de un original: es desconocido, es a su vez un duplicado o está en su selección.
admin-error-not-found = Este comentario ya no existe.
admin-error-offline = No se puede contactar con el servidor.
admin-error-other = El servidor lo ha rechazado ({ $code }).
admin-original-example = UF-XXXX-XXXX
