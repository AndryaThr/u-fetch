---
summary: Lo esencial de u-fetch en un navegador, sin cuenta. Un navegador limita las API que puede llamar; la aplicación de escritorio no tiene ese límite.
next: browser-limits.md, cli/serve.md, installation.md
---

# Versión web

La [aplicación web](https://u-fetch.herilanto.com/app/) funciona por completo en su navegador: sin cuenta y sin ningún servidor que vea sus datos. Una vez abierta, funciona sin conexión y se instala como una aplicación.

## Dónde viven las colecciones

- **En el navegador**: un almacenamiento privado de este navegador. Borrar los datos del sitio lo elimina, y la navegación privada no conserva nada: exporte sus colecciones con regularidad.
- **Carpeta de este ordenador** (Chrome, Edge): una carpeta real, que la aplicación de escritorio también puede abrir. El navegador vuelve a pedir su permiso en cada visita, salvo que lo conceda de forma permanente.

Solo una pestaña a la vez puede abrir u-fetch.

## Lo que hace la versión web

La versión web se limita a lo esencial:

- colecciones y carpetas, peticiones HTTP con sus parámetros, cabeceras y cuerpo;
- **autenticación**: ninguna, Basic, Bearer, clave de API y OAuth 2;
- variables y entornos, respuesta, historial, búsqueda, importación y exportación.

Todo lo demás está en la [aplicación de escritorio](../downloads.md), gratuita: automatizaciones, scripts y pruebas, tiempo real, GraphQL, gRPC, SOAP, modelos de lenguaje, MCP, pruebas de carga, captura, plugins, git, matriz de entornos, inspección de la conexión y ajustes avanzados. El botón **(i)**, abajo a la izquierda, recuerda la lista.

Una colección que usa estas funciones se abre igualmente, y no pierde nada:

- un elemento de otro tipo se marca como «solo escritorio», y su archivo no cambia;
- una petición que tiene scripts o pruebas lo indica, y se envía sin ejecutarlos;
- una petición cuya autenticación falta aquí no se envía, y dice por qué.

## Lo que un navegador no permite

Para eliminar estos límites sin instalar la aplicación de escritorio, conecte la página al agente `ufetch serve`, que funciona en su ordenador, o a un relé de equipo.

| Función                                                        | Navegador solo             | Con un relé | Con el agente |
| -------------------------------------------------------------- | -------------------------- | ----------- | ------------- |
| API que no autoriza los navegadores (CORS)                     | no                         | sí          | sí            |
| `Cookie`, `Host`, `Origin` y otras cabeceras reservadas        | no                         | sí          | sí            |
| Certificados de cliente, proxies, versión HTTP, NTLM, Kerberos | no                         | no          | sí            |
| Tiempos detallados                                             | si el servidor lo autoriza | parciales   | sí            |

Con el agente, la página es la aplicación completa. Con un relé sigue siendo la versión web: el relé solo sirve para llegar a las API que rechazan los navegadores. Ambos se describen en [`ufetch serve`](cli/serve.md).

## Secretos

Un navegador no tiene llavero del sistema: los secretos y los tokens van a una caja fuerte cifrada. Usted elige su frase de contraseña la primera vez y la vuelve a escribir en cada visita. Una frase perdida no se puede recuperar.

## Inicio de sesión OAuth 2

El proveedor le devuelve a `callback.html`, en la carpeta de la aplicación (`https://u-fetch.herilanto.com/app/callback.html`): añada esta dirección a las direcciones de retorno de su cliente OAuth.

## Alojarla usted mismo

Cada versión incluye `u-fetch-web-<version>.zip`, en [GitHub](https://github.com/AndryaThr/u-fetch/releases): descomprímala en una carpeta de cualquier servidor web, con HTTPS. No hay nada más que ejecutar, y la página se aísla sola si su servidor no envía ninguna cabecera particular. Con estas, lo está desde la primera visita:

:::tabs

### nginx

```nginx
location /u-fetch/ {
  add_header Cross-Origin-Opener-Policy   "same-origin"     always;
  add_header Cross-Origin-Embedder-Policy "require-corp"    always;
  add_header Content-Security-Policy      "frame-ancestors 'self'" always;
  add_header X-Content-Type-Options       "nosniff"         always;
  add_header Referrer-Policy              "no-referrer"     always;
  add_header Cache-Control                "no-cache"        always;
}
```

### Caddy

```caddyfile
header /u-fetch/* {
  Cross-Origin-Opener-Policy "same-origin"
  Cross-Origin-Embedder-Policy "require-corp"
  Content-Security-Policy "frame-ancestors 'self'"
  X-Content-Type-Options "nosniff"
  Referrer-Policy "no-referrer"
  Cache-Control "no-cache"
}
```

:::

`no-cache` no impide guardar los archivos: el navegador comprueba que están al día, primero `sw.js`, y una versión nueva llega enseguida.

La página envía sus comentarios a su propio servidor, que no los espera. Para ocultar el formulario, escriba `off` en `index.html`:

```html
<meta name="u-fetch-feedback" content="off" />
```
