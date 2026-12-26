---
summary: Registre el tráfico de un navegador, una aplicación o un emulador, y convierta en peticiones los intercambios que elija.
badge: desktop
next: import-export.md, requests.md, settings.md
---

# Capturar el tráfico

El proxy de captura registra los intercambios HTTP de un navegador, una aplicación o un emulador. Después eliges cuáles se convierten en peticiones de la colección.

## Capturar

1. Abre una colección, luego la herramienta **Proxy de captura**, y haz clic en **Iniciar**.
2. Usa la dirección mostrada (`http://127.0.0.1:8899` por defecto) como proxy HTTP y HTTPS del programa que quieres observar.
3. Usa ese programa: los intercambios aparecen a medida que ocurren. Los filtros actúan sobre la URL, el método, el estado y el contenido.
4. Marca los intercambios útiles y haz clic en **Importar la selección…**.

Se reconoce el protocolo: HTTP, GraphQL, SOAP, WebSocket y flujos de eventos (SSE). Los mensajes recibidos se guardan con la petición.

El proxy solo escucha en este equipo. Cerrar la ventana no lo detiene; salir de u-fetch lo detiene y borra la captura.

## Leer el tráfico HTTPS

El programa observado debe confiar en la autoridad de certificación creada en tu equipo. No se instala nada sin tu consentimiento:

- **Instalar en el sistema** la añade al almacén de certificados, tras una confirmación. **Quitar del sistema** la elimina: hazlo cuando termines.
- **Guardar el certificado…** da un archivo `.crt` para añadirlo a un solo programa: un perfil de navegador, un emulador.

La clave de esta autoridad es propia de tu equipo y se queda en su llavero.

## Credenciales

Al importar, los encabezados de identificación (`Authorization`, `Cookie`, claves de API) se convierten en variables secretas de un entorno nuevo: sus valores van al llavero, no a los archivos. Las contraseñas enviadas en un body se quedan en la petición: revisa la vista previa.

Una exportación **HAR** contiene los intercambios tal cual, con cookies y tokens.

## Ajustes

En **Ajustes › Proxy de captura**: el puerto, los hosts ignorados (ni descifrados ni registrados, por ejemplo `["*.banco.es"]`) y el tamaño a partir del cual se corta un body registrado.

## Límites

- Las aplicaciones que solo aceptan su propio certificado (_certificate pinning_) rechazan la conexión: añade su host a los hosts ignorados.
- El proxy llega a los servidores directamente, sin el proxy configurado para tus peticiones.
- El body binario de una petición no se conserva ni en el HAR ni en la importación.
- HTTP/3 no se captura: los navegadores vuelven a HTTP/2 detrás de un proxy.
