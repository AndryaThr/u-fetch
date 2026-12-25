# Ajustes y atajos

`Ctrl+,` abre los ajustes. Debajo de cada valor, u-fetch muestra de dónde viene y permite volver al valor heredado.

## Niveles

Del más débil al más fuerte:

1. Los valores por defecto de la aplicación.
2. El ordenador: `config\settings.default.yaml` en la carpeta de instalación en Windows, `/etc/u-fetch/settings.yaml` en Linux. Un administrador puede poner ahí un proxy o una autoridad.
3. Usted: `%APPDATA%\u-fetch\settings.yaml` en Windows, `~/.config/u-fetch/settings.yaml` en Linux.
4. La colección, luego la carpeta y luego la solicitud, en lo que toca a las solicitudes.
5. Las opciones de la línea de comandos.

El archivo se puede modificar a mano: un cambio se aplica de inmediato, y un valor no válido se ignora con una advertencia. [`ufetch settings`](cli/settings.md) hace lo mismo en un terminal.

## Accesos a la red

u-fetch no contacta con ningún servidor por su cuenta. El fetch automático y la búsqueda de actualizaciones están desactivados por defecto. No hay telemetría.

## Atajos

| Atajo                        | Acción                              |
| ---------------------------- | ----------------------------------- |
| `Ctrl+K`                     | Paleta de comandos                  |
| `Ctrl+Intro`                 | Enviar la solicitud                 |
| `Ctrl+S`                     | Guardar                             |
| `Ctrl+T`, `Ctrl+W`           | Nueva pestaña, cerrar la pestaña    |
| `Ctrl+Mayús+T`               | Reabrir la pestaña cerrada          |
| `Ctrl+Tab`, `Ctrl+Mayús+Tab` | Pestaña siguiente, pestaña anterior |
| `Ctrl+Mayús+F`               | Buscar en todas las colecciones     |
| `Ctrl+1` a `Ctrl+9`          | Colección favorita                  |
| `Ctrl+B`                     | Mostrar u ocultar la barra lateral  |
| `Ctrl+Alt+L`                 | Respuesta debajo o al lado          |
| `Ctrl+=`, `Ctrl+-`, `Ctrl+0` | Ampliar, reducir, tamaño normal     |
| `Ctrl+Mayús+N`               | Nueva ventana                       |
| `Ctrl+,`                     | Ajustes                             |

Los atajos se cambian en **Ajustes > Atajos**.
