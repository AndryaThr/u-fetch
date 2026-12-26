---
summary: Una página web solo puede leer la respuesta de un servidor que la autoriza. Esta regla, llamada CORS, la aplica el navegador y u-fetch no puede desactivarla. La aplicación de escritorio no tiene este límite.
next: web.md, cli/serve.md, installation.md, faq.md
---

# Límites del navegador

## Por qué se rechaza una petición

Una página abierta en un navegador convive con todos sus demás sitios, donde usted ha iniciado sesión. Si pudiera leer cualquier dirección, una página maliciosa leería su correo o su cuenta bancaria. Por eso los navegadores aplican una regla: una página solo lee la respuesta de otro sitio si ese sitio lo permite, con una cabecera `Access-Control-Allow-Origin`. Es CORS, de _Cross-Origin Resource Sharing_.

La [versión web](web.md) de u-fetch es una página como las demás. Cuando envía una petición a `https://www.google.com`, el navegador llega al servidor, no ve ninguna autorización y se guarda la respuesta. u-fetch solo sabe que la petición falló: el navegador no dice si el servidor era inalcanzable o si no dio su permiso.

:::info

No es un defecto del servidor ni de u-fetch. La misma dirección responde en la aplicación de escritorio, porque no es una página web.

:::

## Tres formas de evitarlo

| Usted quiere…                                                | Use                                             | Qué hace falta          |
| ------------------------------------------------------------ | ----------------------------------------------- | ----------------------- |
| Llamar a cualquier API, todos los días                       | La [aplicación de escritorio](/es/downloads/)   | Una instalación         |
| Seguir en el navegador, en su ordenador                      | El agente local, [`ufetch serve`](cli/serve.md) | Un comando que ejecutar |
| Dar acceso a todo un equipo sin instalar nada en cada puesto | Un [relé de equipo](cli/serve.md)               | Un servidor propio      |

No hay un relé público, y es a propósito: sus tokens y contraseñas pasarían por un servidor que no es suyo.

## Autorizar la versión web en su API

Si la API es suya, puede autorizar la página. Su origen es `https://u-fetch.herilanto.com`, sin ruta.

:::warning

Autorice solo los métodos y las cabeceras necesarios, y evite hacerlo en producción para una API que depende de cookies. No responda nunca `*` junto con `Access-Control-Allow-Credentials`.

:::

:::tabs

### Express

```js
import cors from "cors";

app.use(
  cors({
    origin: "https://u-fetch.herilanto.com",
    methods: ["GET", "POST", "PUT", "PATCH", "DELETE"],
    allowedHeaders: ["Authorization", "Content-Type"],
  }),
);
```

### FastAPI

```python
from fastapi.middleware.cors import CORSMiddleware

app.add_middleware(
    CORSMiddleware,
    allow_origins=["https://u-fetch.herilanto.com"],
    allow_methods=["GET", "POST", "PUT", "PATCH", "DELETE"],
    allow_headers=["Authorization", "Content-Type"],
)
```

### Spring

```java
@Configuration
class CorsConfig implements WebMvcConfigurer {
  @Override
  public void addCorsMappings(CorsRegistry registry) {
    registry.addMapping("/**")
        .allowedOrigins("https://u-fetch.herilanto.com")
        .allowedMethods("GET", "POST", "PUT", "PATCH", "DELETE")
        .allowedHeaders("Authorization", "Content-Type");
  }
}
```

### nginx

```text
location /api/ {
  add_header Access-Control-Allow-Origin "https://u-fetch.herilanto.com" always;
  add_header Access-Control-Allow-Methods "GET, POST, PUT, PATCH, DELETE" always;
  add_header Access-Control-Allow-Headers "Authorization, Content-Type" always;
  if ($request_method = OPTIONS) { return 204; }
  proxy_pass http://127.0.0.1:8080;
}
```

### Caddy

```text
api.example.com {
  @preflight method OPTIONS
  header Access-Control-Allow-Origin "https://u-fetch.herilanto.com"
  header Access-Control-Allow-Methods "GET, POST, PUT, PATCH, DELETE"
  header Access-Control-Allow-Headers "Authorization, Content-Type"
  respond @preflight 204
  reverse_proxy 127.0.0.1:8080
}
```

:::

Antes de una petición que no es un simple `GET`, el navegador pide permiso al servidor con una petición `OPTIONS`. El servidor debe responderla sin pedir contraseña.

## Qué más decide el navegador

- **Cabeceras**: `Cookie`, `Host`, `Origin`, `Referer` y algunas otras las escribe el navegador. La página no puede cambiarlas. Por defecto tampoco lee todas las cabeceras de la respuesta, salvo las que el servidor nombra en `Access-Control-Expose-Headers`.
- **Conexión**: el proxy, los certificados de cliente y las versiones de TLS y HTTP son los del navegador. Un certificado no válido se rechaza, sin excepción posible.
- **Red local**: desde una página HTTPS, algunos navegadores rechazan las direcciones `http://`, o piden su permiso antes de llegar a `localhost` o a una red privada.
- **Almacenamiento**: sus colecciones están en el almacenamiento del navegador. Borrar los datos del sitio las elimina.
