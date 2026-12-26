---
summary: La aplicación no recoge nada por su cuenta. Solo recibimos los comentarios que usted escribe y envía. Este sitio cuenta sus páginas sin cookies y sin registrar su dirección IP.
---

# Privacidad

Último cambio: 2026-12-26.

## La aplicación de escritorio y el comando

No tienen cuenta ni telemetría, ni siquiera el número de inicios. Solo contactan con los servidores que usted pide: los de sus peticiones, sus repositorios git, su proveedor de modelos, sus proxys. Lo único que pueden enviarnos son unos comentarios, cuando usted los escribe y hace clic en «Enviar».

| Datos                                | Dónde están                                   | Cómo eliminarlos                        |
| ------------------------------------ | --------------------------------------------- | --------------------------------------- |
| Colecciones                          | La carpeta que eligió, como archivos de texto | Elimine la carpeta                      |
| Historial, cookies, valores actuales | La carpeta `.ufetch/` de cada colección       | Elimine esa carpeta                     |
| Secretos y tokens                    | El llavero de su sistema                      | Desde la aplicación, o desde el llavero |
| Ajustes                              | Su carpeta de usuario                         | Vea [Ajustes](../docs/settings.md)      |

Lo que envía a un alojamiento git o a un proveedor de modelos sigue sus propias reglas.

## La aplicación web

Funciona en su navegador. Colecciones, historial y ajustes se quedan en su almacenamiento privado; los secretos están en una caja fuerte cifrada con su frase de contraseña. Borrar los datos del sitio en el navegador lo elimina todo.

No se mide nada en ella: ni peticiones, ni clics, ni errores.

Sus peticiones salen de su navegador y van directas a los servidores que llama. Solo pasan por un relé o un agente si usted conecta uno, y este es suyo o de su equipo.

## Los comentarios que envía

Puede escribirnos desde la aplicación, desde la versión web o desde este sitio. Nada sale antes de hacer clic en «Enviar». La información técnica se muestra con su valor exacto y solo acompaña a su texto si su casilla está marcada. Nunca se añade ninguna petición, dirección, respuesta, variable ni nombre de colección.

Los usamos para corregir y mejorar u-fetch, y para responderle si dejó un correo. No se venden, no se comparten y no se usan para publicidad. Esto es todo lo que se registra:

| Qué                                                                   | Nombre en la base                                                                                    |
| --------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| Número de seguimiento                                                 | `feedback.ticket`, `feedback.id`                                                                     |
| Tipo elegido                                                          | `feedback.kind`                                                                                      |
| Lo que usted escribió                                                 | `feedback.title`, `feedback.message`, `feedback.steps`, `feedback.expected`, `feedback.actual`       |
| Su correo, si lo dio                                                  | `feedback.email`                                                                                     |
| Versión, sistema e idioma, si marcó la casilla                        | `feedback.version`, `feedback.system`, `feedback.language`                                           |
| De dónde viene: escritorio, web o sitio                               | `feedback.source`                                                                                    |
| Fecha de recepción, fecha de cierre                                   | `feedback.created_at`, `feedback.closed_at`                                                          |
| Nuestra clasificación: estado, original de un duplicado, nota interna | `feedback.status`, `feedback.duplicate_of`, `feedback.note`                                          |
| Huella del texto, para rechazar dos veces el mismo                    | `feedback.content_hash`                                                                              |
| Fechas de los cambios de estado                                       | `feedback_history.id`, `feedback_history.feedback`, `feedback_history.at`, `feedback_history.status` |

## Este sitio

- No pone ninguna cookie, no muestra publicidad y no carga nada de otro dominio.
- Recuerda su tema y los pasos marcados de un tutorial en el almacenamiento de su navegador. Eso nunca sale de él.
- Cuenta las páginas vistas y las descargas, para saber qué se lee y qué sistemas importan. Una visita nunca se registra sola: solo suma uno a los totales del día.
- Su dirección IP sirve en memoria para limitar abusos y estimar el número de visitantes del día, mezclada con un valor al azar que cambia cada día y no se guarda. Nunca se escribe, ni en nuestra base ni en nuestros registros.
- Este sitio y su aplicación web pasan por Cloudflare, que transporta los datos y los protege de abusos. Cloudflare ve por tanto su dirección IP y lo que pasa por él, comentarios incluidos, según [su política de privacidad](https://www.cloudflare.com/privacypolicy/).
- Si su navegador envía «Do Not Track» o «Global Privacy Control», no se cuenta nada.

| Qué se cuenta                                                    | Nombre en la base                                                                                           |
| ---------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| Páginas leídas, por página, y clics en «Abrir la aplicación web» | `views`, `page`, `open-app`                                                                                 |
| Visitantes estimados, por día                                    | `visitors`                                                                                                  |
| Dominio del sitio del que viene, nunca su dirección completa     | `referrer`                                                                                                  |
| Idioma, familia de navegador y familia de sistema                | `language`, `browser`, `system`                                                                             |
| Descargas por día, por versión, sistema y tipo de paquete        | `downloads`, `download-version`, `download-system`, `download-kind`                                         |
| Cada descarga: su fecha y su archivo, sin nada sobre usted       | `downloads.id`, `downloads.at`, `downloads.version`, `downloads.file`, `downloads.system`, `downloads.kind` |

## Dónde y cuánto tiempo

Todo se guarda en el servidor de este sitio, administrado por una sola persona. Cada día se hacen copias; están cifradas y se eliminan a los 30 días.

- Correo: se borra 90 días después de cerrar los comentarios.
- Comentarios: se eliminan a los 24 meses.
- Fecha de cada descarga: se borra a los 13 meses. Solo quedan los totales por día, que no dicen nada de una persona.

## Eliminar unos comentarios

Escriba a [{{contact}}](mailto:{{contact}}) con su número de seguimiento, que se muestra tras el envío. No se pide cuenta ni documento de identidad. Salen de las copias 30 días después como máximo.

## Sus derechos y contacto

Puede preguntar qué tenemos sobre usted, hacer que se corrija o se elimine, y reclamar ante la autoridad de protección de datos de su país. Escriba a [{{contact}}](mailto:{{contact}}).
