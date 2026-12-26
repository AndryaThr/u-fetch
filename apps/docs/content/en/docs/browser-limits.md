---
summary: A web page may only read the answer of a server that allows it. This rule, called CORS, is applied by the browser and u-fetch cannot switch it off. The desktop app does not have this limit.
next: web.md, cli/serve.md, installation.md, faq.md
---

# Browser limits

## Why a request is refused

A page opened in a browser runs next to all your other sites, where you are signed in. If it could read any address, a malicious page could read your mail or your bank account. Browsers therefore apply one rule: a page reads the answer of another site only if that site says so, with an `Access-Control-Allow-Origin` header. This is CORS, for _Cross-Origin Resource Sharing_.

The [web version](web.md) of u-fetch is a page like any other. When you send a request to `https://www.google.com`, the browser contacts the server, sees no permission, and keeps the answer to itself. u-fetch only learns that the request failed: the browser does not say whether the server was unreachable or did not give its permission.

:::info

This is not a fault of the server, nor of u-fetch. The same address answers in the desktop app, because it is not a web page.

:::

## Three ways around it

| You want to…                                                             | Use                                             | What it takes          |
| ------------------------------------------------------------------------ | ----------------------------------------------- | ---------------------- |
| Call any API, every day                                                  | The [desktop app](/downloads/)                  | An installation        |
| Stay in the browser on your computer                                     | The local agent, [`ufetch serve`](cli/serve.md) | One command to run     |
| Give access to a whole team without installing anything on each computer | A [team relay](cli/serve.md)                    | One server of your own |

There is no public relay, on purpose: your tokens and passwords would go through a server that is not yours.

## Allow the web version in your own API

If the API is yours, it can allow the page. Its origin is `https://u-fetch.herilanto.com`, without a path.

:::warning

Only allow the methods and headers you need, and avoid doing it in production for an API that relies on cookies. Never answer `*` together with `Access-Control-Allow-Credentials`.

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

Before a request that is not a simple `GET`, the browser asks for permission with an `OPTIONS` request. The server must answer it without asking for a password.

## What else a browser decides

- **Headers**: `Cookie`, `Host`, `Origin`, `Referer` and a few others are written by the browser. The page cannot change them. By default it cannot read the response headers either, unless the server lists them in `Access-Control-Expose-Headers`.
- **Connection**: proxy, client certificates, TLS and HTTP versions are those of the browser. An invalid certificate is refused, without an exception.
- **Local network**: from an HTTPS page, some browsers refuse `http://` addresses, or ask for your permission before they reach `localhost` or a private network.
- **Storage**: your collections are in the storage of the browser. Clearing the data of the site deletes them.
