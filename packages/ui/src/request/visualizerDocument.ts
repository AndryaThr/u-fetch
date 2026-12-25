// Le paquet entier est embarqué : le rendu a lieu DANS l'iframe, pas dans l'app.
import handlebarsSource from "handlebars/dist/handlebars.min.js?raw";
import type { Visualizer } from "../bindings";

/** Sérialise une valeur pour un <script> sans permettre d'en sortir. */
const scriptJson = (value: unknown) =>
  JSON.stringify(value === undefined ? null : value).replace(/</g, "\\u003c");

/** Origines acceptées : http(s) seulement, sans guillemet ni espace. */
const cleanOrigins = (origins: readonly string[]) =>
  origins.filter((origin) => /^https?:\/\/[A-Za-z0-9.*:-]+$/.test(origin));

/**
 * Document de l'iframe du visualiseur (plan 59) : CSP stricte, Handlebars embarqué,
 * données de cette réponse seulement. `allowedOrigins` vient de
 * `ufetch.yaml > visualizer.allowedOrigins`.
 */
export function visualizerDocument(
  visualizer: Visualizer,
  allowedOrigins: readonly string[] = [],
): string {
  const origins = cleanOrigins(allowedOrigins);
  const extra = origins.length ? ` ${origins.join(" ")}` : "";
  const csp = `default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval'; style-src 'unsafe-inline'; img-src data:${extra}; connect-src${origins.length ? ` ${extra.trim()}` : " 'none'"}; font-src data:${extra}`;
  const template = scriptJson(visualizer.template);
  const data = scriptJson(visualizer.data);
  const script = [
    "<script>" + handlebarsSource.replace(/<\/script/gi, "<\\/script") + "</script>",
  ].join("\n");
  return [
    "<!doctype html>",
    '<html><head><meta charset="utf-8">',
    `<meta http-equiv="Content-Security-Policy" content="${csp}">`,
    "<style>html,body{margin:0;padding:8px;font:13px system-ui,sans-serif;color-scheme:light dark}img{max-width:100%}</style>",
    '</head><body><div id="uf-visualizer-root"></div>',
    script,
    "<script>",
    "(function () {",
    `  var source = ${template};`,
    `  var data = ${data};`,
    "  var root = document.getElementById('uf-visualizer-root');",
    "  function activate(container) {",
    "    container.querySelectorAll('script').forEach(function (old) {",
    "      var next = document.createElement('script');",
    "      next.textContent = old.textContent; old.replaceWith(next);",
    "    });",
    "  }",
    "  function render() {",
    "    try {",
    "      root.innerHTML = Handlebars.compile(source)(data);",
    "      activate(root);",
    "    } catch (error) {",
    "      root.textContent = String(error);",
    "    }",
    "    window.parent.postMessage({ source: 'uf-visualizer', type: 'resize', height: document.documentElement.scrollHeight }, '*');",
    "  }",
    "  window.pm = { getData: function (callback) { if (typeof callback === 'function') callback(data); return data; } };",
    "  window.addEventListener('message', function (event) {",
    "    var message = event.data;",
    "    if (!message || typeof message !== 'object') return;",
    "    if (message.source === 'uf-parent' && message.type === 'data') { data = message.data; render(); }",
    "    if (message.type === 'pm.getData') {",
    "      window.parent.postMessage({ source: 'uf-visualizer', type: 'pm.getData', data: data }, '*');",
    "    }",
    "  });",
    "  if (typeof ResizeObserver !== 'undefined') {",
    "    new ResizeObserver(function () {",
    "      window.parent.postMessage({ source: 'uf-visualizer', type: 'resize', height: document.documentElement.scrollHeight }, '*');",
    "    }).observe(document.body);",
    "  }",
    "  render();",
    "})();",
    "</script></body></html>",
  ].join("\n");
}
