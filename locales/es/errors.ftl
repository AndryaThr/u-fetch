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
error-window-open-failed = No se puede abrir una nueva ventana: { $reason }
