# Versión web

La [aplicación web](https://u-fetch.herilanto.com/app/) funciona por completo en su navegador: sin cuenta y sin ningún servidor que vea sus datos. Una vez abierta, funciona sin conexión y se instala como una aplicación.

## Dónde viven las colecciones

- **En el navegador**: un almacenamiento privado de este navegador. Borrar los datos del sitio lo elimina, y la navegación privada no conserva nada: exporte sus colecciones con regularidad.
- **Carpeta de este ordenador** (Chrome, Edge): una carpeta real, que la aplicación de escritorio también puede abrir. El navegador vuelve a pedir su permiso en cada visita, salvo que lo conceda de forma permanente.

Solo una pestaña a la vez puede abrir u-fetch.

## Lo que falta

Estas funciones se muestran, pero necesitan la [aplicación de escritorio](../downloads.md), gratuita. El botón **(i)**, abajo a la izquierda, recuerda la lista.

- **Git**: abrir un repositorio, confirmar, sincronizar.
- **Plugins**.
- **Proxy de captura**.
- **Pruebas de carga**.
- **gRPC** y **MCP**.

## Lo que un navegador no permite

Para eliminar estos límites sin instalar la aplicación de escritorio, conecte la página al agente `ufetch serve`, que funciona en su ordenador, o a un relé de equipo.

| Función                                                        | Navegador solo             | Con un relé               | Con el agente |
| -------------------------------------------------------------- | -------------------------- | ------------------------- | ------------- |
| API que no autoriza los navegadores (CORS)                     | no                         | sí                        | sí            |
| `Cookie`, `Host`, `Origin` y otras cabeceras reservadas        | no                         | sí                        | sí            |
| Certificados de cliente, proxies, versión HTTP, NTLM, Kerberos | no                         | no                        | sí            |
| Tiempos detallados                                             | si el servidor lo autoriza | parciales                 | sí            |
| WebSocket, flujos de eventos                                   | sin cabeceras de conexión  | sin cabeceras de conexión | sí            |
| gRPC, MQTT por TCP, git por SSH                                | no                         | no                        | sí            |

Con el agente vuelven todas las funciones de la lista anterior; con un relé, solo git por HTTPS. El agente y el relé se describen en [`ufetch serve`](cli/serve.md).

## Secretos

Un navegador no tiene llavero del sistema: los secretos y los tokens van a una caja fuerte cifrada. Usted elige su frase de contraseña la primera vez y la vuelve a escribir en cada visita. Una frase perdida no se puede recuperar.

## Inicio de sesión OAuth 2

El proveedor le devuelve a `callback.html`, en la carpeta de la aplicación (`https://u-fetch.herilanto.com/app/callback.html`): añada esta dirección a las direcciones de retorno de su cliente OAuth.
