# Preguntas y respuestas

## ¿Hace falta una cuenta?

No. No hay cuenta ni telemetría, y sus colecciones y peticiones nunca pasan por un servidor nuestro. Solo recibimos los comentarios que usted decide enviar.

## ¿Dónde están mis datos?

En la carpeta de cada colección, como archivos de texto. El historial, las cookies y los valores actuales se quedan en su carpeta `.ufetch/`, en este ordenador. Los secretos están en el llavero de su sistema.

## ¿Cómo comparto una colección?

Con Git: envíe la carpeta a un repositorio que su equipo pueda leer. Vea [Git](git.md).

## ¿Por qué no se ejecutan los scripts?

La colección aún no está aprobada. Lea sus scripts y elija **Aprobar scripts**. En un terminal: [`ufetch collections trust`](cli/collections.md).

## Se rechaza un certificado

El servidor usa una autoridad que su sistema no conoce. Añádala en los ajustes, con los certificados. Desactivar el control también le oculta el problema a usted: evítelo fuera de un servidor de prueba.

## Las solicitudes fallan detrás de un proxy

u-fetch sigue el proxy del sistema. Elija otro en **Ajustes > Red y TLS**, con sus exclusiones.

## Falta un secreto

El valor no está en el llavero de este ordenador. Escríbalo cuando u-fetch lo pida, o pase `UFETCH_VAR_<nombre>` en un terminal. En un Linux sin llavero, solo es posible la segunda opción.

## ¿Puedo modificar los archivos a mano?

Sí. La aplicación muestra el cambio de inmediato. Un [JSON Schema](format-reference.md) permite completar el texto en su editor, y [`ufetch fmt`](cli/fmt.md) pone un archivo en orden.

## ¿Se abrirán mis archivos en las próximas versiones?

Sí: vea el compromiso en [Formato de archivos](format.md#compatibilidad).

## ¿Por qué la versión web rechaza mi petición?

Un navegador solo deja que una página llame a los servidores que la aceptan. Esta regla, llamada CORS, protege sus visitas; la versión web no puede desactivarla. [Límites del navegador](browser-limits.md) muestra cómo permitirla en su propia API, y tres formas de evitarla.

## ¿Qué versión elegir?

La versión web para descubrir u-fetch o llamar a una API que acepta navegadores. La [aplicación de escritorio](../downloads.md) para todo lo demás: llama a cualquier servidor y contiene todas las funciones.

## ¿Qué sistemas se admiten?

Windows y Linux, y una [versión web](web.md).
