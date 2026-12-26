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
