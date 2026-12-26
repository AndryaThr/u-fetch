---
summary: Une page web ne peut lire que la réponse d’un serveur qui l’autorise. Cette règle, appelée CORS, est appliquée par le navigateur et u-fetch ne peut pas la lever. L’application de bureau n’a pas cette limite.
next: web.md, cli/serve.md, installation.md, faq.md
---

# Limites du navigateur

## Pourquoi une requête est refusée

Une page ouverte dans un navigateur côtoie tous vos autres sites, où vous êtes connecté. Si elle pouvait lire n’importe quelle adresse, une page malveillante lirait votre messagerie ou votre compte en banque. Les navigateurs appliquent donc une règle : une page ne lit la réponse d’un autre site que si ce site le dit, par un en-tête `Access-Control-Allow-Origin`. C’est CORS, pour _Cross-Origin Resource Sharing_.

La [version web](web.md) d’u-fetch est une page comme les autres. Quand vous envoyez une requête à `https://www.google.com`, le navigateur joint le serveur, ne voit aucune autorisation et garde la réponse pour lui. u-fetch apprend seulement que la requête a échoué : le navigateur ne dit pas si le serveur était injoignable ou s’il n’a pas donné son accord.

:::info

Ce n’est un défaut ni du serveur, ni d’u-fetch. La même adresse répond dans l’application de bureau, parce que ce n’est pas une page web.

:::

## Trois façons de s’en passer

| Vous voulez…                                                           | Prenez                                        | Ce qu’il faut         |
| ---------------------------------------------------------------------- | --------------------------------------------- | --------------------- |
| Appeler n’importe quelle API, tous les jours                           | L’[application de bureau](/fr/downloads/)     | Une installation      |
| Rester dans le navigateur, sur votre ordinateur                        | L’agent local, [`ufetch serve`](cli/serve.md) | Une commande à lancer |
| Donner l’accès à toute une équipe sans rien installer sur chaque poste | Un [relais d’équipe](cli/serve.md)            | Un serveur à vous     |

Il n’y a pas de relais public, et c’est voulu : vos jetons et vos mots de passe passeraient par un serveur qui n’est pas le vôtre.

## Autoriser la version web dans votre API

Si l’API est à vous, elle peut autoriser la page. Son origine est `https://u-fetch.herilanto.com`, sans chemin.

:::warning

N’autorisez que les méthodes et les en-têtes utiles, et évitez de le faire en production pour une API qui repose sur des cookies. Ne répondez jamais `*` avec `Access-Control-Allow-Credentials`.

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

Avant une requête qui n’est pas un simple `GET`, le navigateur demande l’accord du serveur par une requête `OPTIONS`. Le serveur doit y répondre sans demander de mot de passe.

## Ce que le navigateur décide aussi

- **En-têtes** : `Cookie`, `Host`, `Origin`, `Referer` et quelques autres sont écrits par le navigateur. La page ne peut pas les changer. Par défaut, elle ne lit pas non plus tous les en-têtes de la réponse, sauf ceux que le serveur cite dans `Access-Control-Expose-Headers`.
- **Connexion** : proxy, certificats client, versions de TLS et de HTTP sont ceux du navigateur. Un certificat invalide est refusé, sans exception possible.
- **Réseau local** : depuis une page en HTTPS, certains navigateurs refusent les adresses en `http://`, ou demandent votre accord avant de joindre `localhost` ou un réseau privé.
- **Stockage** : vos collections sont dans le stockage du navigateur. Effacer les données du site les supprime.
