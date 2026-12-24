// Page qui appelle l'API comme une application web (plan 61) : XHR, `fetch`,
// GraphQL, SOAP, WebSocket et flux d'événements.
const SOAP =
  '<e:Envelope xmlns:e="http://schemas.xmlsoap.org/soap/envelope/" xmlns:c="urn:catalog"><e:Body><c:GetProductRequest><c:id>7</c:id></c:GetProductRequest></e:Body></e:Envelope>';

/** Exécuté dans la page ; ne dépend de rien d'autre que de `soap`. */
async function calls(soap) {
  const post = (url, type, body) =>
    fetch(url, { method: "POST", headers: { "content-type": type }, body });
  const xhr = () =>
    new Promise((resolve, reject) => {
      const request = new XMLHttpRequest();
      request.open("GET", "/anything/xhr?page=2");
      request.setRequestHeader("authorization", "Bearer secret-du-navigateur");
      request.onload = resolve;
      request.onerror = () => reject(new Error("xhr"));
      request.send();
    });
  const socket = () =>
    new Promise((resolve, reject) => {
      const ws = new WebSocket(`${location.origin.replace("http", "ws")}/ws/echo`, "chat.v2");
      ws.onopen = () => ws.send(ws.protocol);
      let received = false;
      ws.onmessage = () => {
        received = true;
        ws.close();
      };
      ws.onclose = () => (received ? resolve() : reject(new Error("websocket sans réponse")));
      ws.onerror = () => reject(new Error("websocket"));
    });
  const events = () =>
    new Promise((resolve) => {
      const source = new EventSource("/sse?count=3");
      source.addEventListener("end", () => resolve(source.close()));
    });
  try {
    await xhr();
    await (await fetch("/gzip")).json();
    await post("/anything/orders", "application/json", '{"id":1}');
    await post("/graphql", "application/json", '{"query":"query Page { __typename }"}');
    await post("/soap", "text/xml", soap);
    await socket();
    await events();
    document.title = "fini";
  } catch (error) {
    document.title = `échec : ${error.message}`;
  }
}

const PAGE = `<!doctype html>
<html lang="fr">
  <head><meta charset="utf-8" /><title>en cours</title><link rel="icon" href="data:," /></head>
  <body><script>(${calls})(${JSON.stringify(SOAP).replaceAll("</", "<\\/")});</script></body>
</html>
`;

export function pagesRoutes(router) {
  router.add(
    "GET",
    "/pages/calls",
    "Page HTML qui appelle l'API ; son titre devient « fini »",
    (ctx) => {
      ctx.res.writeHead(200, { "content-type": "text/html; charset=utf-8" });
      ctx.res.end(PAGE);
    },
  );
}
