# Git

Una colección es una carpeta en un repositorio Git: el suyo propio, o el de su proyecto. u-fetch usa el Git instalado en su ordenador, con sus claves y su configuración. Nada se envía sin una acción suya.

## Cada día

La barra inferior muestra el repositorio de la colección, la rama, los archivos preparados o modificados, y los commits por traer o enviar. Un clic abre la herramienta **Git**; los botones de la derecha hacen fetch, pull o push.

Abra la herramienta **Git**:

1. **Cambios** muestra los archivos modificados. Marque archivos, o solo algunas líneas.
2. Escriba un mensaje y haga commit. El análisis de secretos lee antes los archivos y detiene el commit si encuentra un token o una contraseña.
3. **Pull** y luego **Push**.

Ramas, repositorios remotos, etiquetas, stashes, rebase interactivo y gráfico del historial están en la misma ventana. Antes de una operación peligrosa, una vista previa dice lo que se perderá; **Deshacer** vuelve una operación atrás.

## Conflictos

Los archivos se fusionan campo por campo, no línea por línea. Si un compañero cambia la dirección y usted una cabecera, no hay conflicto. Cuando el mismo campo ha cambiado en ambos lados, se elige la versión campo por campo.

Para tener la misma fusión con `git merge` en un terminal, elija instalar el driver de fusión.

## Historial de una solicitud

El menú de una solicitud muestra sus versiones, quién cambió cada campo, y restaura una versión antigua.

## Lo que nunca se confirma en Git

La carpeta `.ufetch/` contiene el historial, las cookies y los valores actuales de las variables. El archivo `.gitignore` escrito por u-fetch la excluye. Los secretos están en el llavero del sistema.
