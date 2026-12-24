import { useEffect, useMemo, useRef, useState } from "react";
// Le paquet entier est embarqué : le rendu a lieu DANS l'iframe, pas dans l'app.
import handlebarsSource from "handlebars/dist/handlebars.min.js?raw";
import type { Visualizer } from "../bindings";

/** Sérialise une valeur pour un <script> sans permettre d'en sortir. */
const scriptJson = (value: unknown) => JSON.stringify(value === undefined ? null : value).replace(/</g, "\\u003c");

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
  const csp =
    `default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:${extra}; connect-src${origins.length ? ` ${extra.trim()}` : " 'none'"}; font-src data:${extra}`;
  const template = scriptJson(visualizer.template);
  const data = scriptJson(visualizer.data);
  const script = [
    "<script>" + handlebarsSource.replace(/<\/script/gi, "<\\/script") + "</script>",
  ].join("\n");
  return [
    "<!doctype html>",
    "<html><head><meta charset=\"utf-8\">",
    `<meta http-equiv="Content-Security-Policy" content="${csp}">`,
    "<style>html,body{margin:0;padding:8px;font:13px system-ui,sans-serif;color-scheme:light dark}img{max-width:100%}</style>",
    "</head><body><div id=\"uf-visualizer-root\"></div>",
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

/**
 * Rendu du gabarit dans une iframe opaque : `sandbox="allow-scripts"` sans
 * `allow-same-origin` → aucun accès à la fenêtre parente ni à l'IPC Tauri.
 * Le parent ne répond qu'aux messages de CETTE iframe et seulement avec ses données.
 */
export function VisualizerView({
  visualizer,
  title,
  allowedOrigins = [],
}: {
  visualizer: Visualizer;
  title: string;
  allowedOrigins?: readonly string[];
}) {
  const frame = useRef<HTMLIFrameElement>(null);
  const [height, setHeight] = useState(320);
  const document = useMemo(
    () => visualizerDocument(visualizer, allowedOrigins),
    [visualizer, allowedOrigins],
  );
  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      const source = frame.current?.contentWindow;
      // Filtre : message de cette iframe uniquement, type connu seulement.
      if (!source || event.source !== source) return;
      const message = event.data as { source?: string; type?: string; height?: number } | null;
      if (!message || message.source !== "uf-visualizer") return;
      if (message.type === "resize" && typeof message.height === "number") {
        setHeight(Math.min(4000, Math.max(60, Math.ceil(message.height))));
      } else if (message.type === "pm.getData") {
        source.postMessage(
          { source: "uf-parent", type: "data", data: visualizer.data },
          "*",
        );
      }
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, [visualizer.data]);
  return (
    <iframe
      ref={frame}
      title={title}
      sandbox="allow-scripts"
      srcDoc={document}
      className="w-full rounded border border-border bg-bg"
      style={{ height }}
    />
  );
}