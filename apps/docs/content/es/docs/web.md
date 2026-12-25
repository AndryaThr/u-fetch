# Versión web

u-fetch también funciona por completo en un navegador: las mismas pantallas, los mismos archivos, sin cuenta y sin ningún servidor que vea sus datos. Una vez abierto, funciona sin conexión y se instala como una aplicación.

## Dónde viven las colecciones

- **En el navegador**: un almacenamiento privado de este navegador. La barra inferior muestra el espacio usado. Borrar los datos del sitio lo elimina: suba sus colecciones a un repositorio git.
- **Carpeta de este ordenador** (Chrome, Edge): una carpeta real, que la aplicación de escritorio también puede abrir. El navegador vuelve a pedir su permiso en cada visita, salvo que lo conceda de forma permanente.

Solo una pestaña a la vez puede abrir u-fetch.

## Secretos

Un navegador no tiene llavero del sistema: los secretos, los tokens OAuth y las cuentas git van a un almacén cifrado. Usted elige su frase de contraseña la primera vez y la escribe de nuevo en cada visita. Una frase de contraseña perdida no se recupera.

## Git

Clone y suba por HTTPS con un token de acceso. SSH necesita el agente: sus claves privadas nunca entran en el navegador. La mayoría de las forjas no permiten que un navegador acceda directamente a sus repositorios: use el agente o un relé de equipo.

Los ajustes «Fetch automático» y «Sincronizar después de cada commit», desactivados por defecto, mantienen una copia en el repositorio remoto sin tener que pensar en ello.

## Inicio de sesión OAuth 2

El proveedor redirige a `callback.html`, en la dirección del sitio (`https://<sitio>/callback.html`): añada esta dirección a las direcciones de retorno de su cliente OAuth.

## Lo que un navegador no permite

| Función                                                                    | Navegador solo             | Con un relé               | Con el agente |
| -------------------------------------------------------------------------- | -------------------------- | ------------------------- | ------------- |
| API que no autoriza los navegadores (CORS)                                 | no                         | sí                        | sí            |
| `Cookie`, `Host`, `Origin` y otras cabeceras reservadas                    | no                         | sí                        | sí            |
| Certificados de cliente, proxies, versión HTTP, NTLM, Kerberos             | no                         | no                        | sí            |
| Tiempos detallados                                                         | si el servidor lo autoriza | parciales                 | sí            |
| WebSocket, flujos de eventos                                               | sin cabeceras de conexión  | sin cabeceras de conexión | sí            |
| gRPC, MQTT por TCP, git por SSH                                            | no                         | no                        | sí            |
| Servidores MCP, servidor mock, proxy de captura, pruebas de carga, plugins | no                         | no                        | sí            |

El agente y el relé se describen en [`ufetch serve`](cli/serve.md).
