---
summary: Escriba una petición, envíela y lea la respuesta en su propio formato. Las respuestas grandes van al disco, y cada envío queda en el historial.
next: variables.md, authentication.md, scripts.md
---

# Solicitudes y respuestas

## Escribir una solicitud

Una solicitud tiene un método, una dirección y pestañas para sus parámetros, cabeceras, cuerpo, autenticación, scripts, pruebas y ajustes.

- **Parámetros de ruta**: escriba `/users/:id` y rellene `id` en los parámetros.
- **Líneas desactivadas**: desmarque la casilla de una línea para conservarla en el archivo sin enviarla.
- **Cuerpo**: JSON, XML, texto, HTML, JavaScript, formulario, URL-encoded o un archivo. Un cuerpo de texto de más de 64 KB se guarda en su propio archivo, junto a la solicitud.
- **Ajustes**: tiempo límite, redirecciones, versión de HTTP, proxy o TLS solo para esta solicitud.

Lo que una solicitud no indica viene de su carpeta, luego de la colección y luego de sus ajustes. La pestaña de autenticación muestra de dónde viene el valor utilizado.

## Enviarla

`Ctrl+Intro` envía la solicitud. **Cancelar** la detiene y cierra la conexión de inmediato.

**Copiar como…** da la misma solicitud para cURL y para los lenguajes y bibliotecas habituales.

## Leer la respuesta

- **Cuerpo**: texto con formato, árbol, tabla, vista previa, hexadecimal. Un cuerpo de cientos de megabytes se abre sin llenar la memoria.
- **Filtro**: una expresión JSONPath como `$.items[*].name`, o una expresión XPath para XML.
- **Tiempos**: resolución del nombre, conexión, TLS, espera y descarga.
- **Pruebas**: el resultado de sus aserciones y scripts.

La vista previa HTML nunca ejecuta los scripts de la página, salvo si lo autoriza en los ajustes. Una página construida por sus scripts puede quedar incompleta: **Abrir en el navegador** la muestra entera.

Las imágenes, los estilos y las fuentes de la página solo se cargan si lo pide, con **Cargar** o, para un sitio elegido, **Siempre**. u-fetch los solicita con el proxy y los certificados de la solicitud, sin cookies ni autenticación. Una página pública no puede hacer que se contacte una dirección de su equipo o de su red. La pestaña **Inspección** enumera estas solicitudes, también las que han fallado.

## Descargar un archivo grande

En cuanto el tamaño anunciado de una respuesta supera los 100 MB, o la cantidad recibida pasa ese umbral, u-fetch se detiene y le pregunta qué hacer: **Guardar en un archivo**, **Recibir de todos modos** o **Cancelar**. El umbral se ajusta en la configuración de las respuestas; 0 desactiva la pregunta. La herramienta de línea de comandos, las automatizaciones y las pruebas de carga no preguntan nada.

**Enviar y guardar en un archivo**, en el menú junto a **Enviar**, escribe la respuesta directamente en el archivo elegido, sin guardarla en memoria. Los scripts y las pruebas se ejecutan entonces sin el cuerpo de la respuesta, igual que por encima de 32 MB.

El tiempo de espera predeterminado de 30 segundos no corta un archivo que sigue llegando: después de los encabezados, solo cuenta el tiempo sin ningún dato. Un tiempo de espera elegido por usted vale para todo el envío.

Una respuesta cancelada o interrumpida sigue siendo legible, marcada como incompleta. **Reanudar** pide el resto si el servidor lo permite; si lo envía todo de nuevo, u-fetch se lo indica.

Un texto enviado por partes se muestra mientras llega. En un flujo sin fin, **Cancelar** conserva lo que ya ha llegado.

## Guardar y comparar

- Los **ejemplos** son respuestas guardadas. Documentan la solicitud y alimentan el [servidor mock](mock.md).
- Los **snapshots** congelan una respuesta de referencia; las siguientes se comparan con ella, con campos ignorados y tolerancias.
- El **historial** guarda lo que ha enviado, solo en este ordenador. Los valores secretos se ocultan, salvo que pida lo contrario.

## Comprobar sin script

La pestaña de pruebas controla el estado, las cabeceras, la duración y el JSON Schema de la respuesta:

```yaml
expect:
  status: [200, 201]
  headers: { Content-Type: application/json }
  maxTimeMs: 500
```

El menú de un valor de la respuesta lo convierte en aserción.
