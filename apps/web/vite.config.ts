import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { brotliCompressSync, constants } from "node:zlib";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig, type Plugin } from "vite";

/** Icônes et manifeste de l'application installable (`cargo xtask icons`). */
const PUBLIC = "../../assets/generated/pwa";

// La mémoire partagée du cœur demande une page isolée des autres origines.
const isolated = {
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
};

// La page joint directement les API : `connect-src` ne peut pas les lister. Mêmes
// règles que `crates/uf-agent/src/page.rs`, qui sert la page d'un relais.
const CSP = [
  "default-src 'self'",
  "img-src 'self' data: blob:",
  "font-src 'self' data:",
  "style-src 'self' 'unsafe-inline'",
  "script-src 'self' 'wasm-unsafe-eval'",
  "worker-src 'self'",
  "connect-src 'self' http: https: ws: wss:",
  "object-src 'none'",
  "base-uri 'none'",
  "form-action 'none'",
];
const headers = {
  ...isolated,
  "Content-Security-Policy": [...CSP, "frame-ancestors 'none'"].join("; "),
  "X-Content-Type-Options": "nosniff",
  "Referrer-Policy": "no-referrer",
};

/**
 * Écrit `sw.js`, qui connaît tous les fichiers, la politique de la page, et le
 * cœur compressé : `ufetch` ne garde que lui, et bien des hébergeurs le servent.
 */
function offline(): Plugin {
  return {
    name: "u-fetch-offline",
    apply: "build",
    transformIndexHtml: {
      order: "post",
      handler: () => [
        {
          tag: "meta",
          attrs: { "http-equiv": "Content-Security-Policy", content: CSP.join("; ") },
          injectTo: "head-prepend",
        },
      ],
    },
    generateBundle: {
      order: "post",
      handler(_options, bundle) {
        const frame = readFileSync("../../packages/ui/src/request/frame.html", "utf8");
        this.emitFile({ type: "asset", fileName: "frame.html", source: frame });
        const files = [
          "./",
          "frame.html",
          ...[...Object.keys(bundle), ...readdirSync(PUBLIC)].filter(
            (name) => name !== "index.html",
          ),
        ];
        const worker = readFileSync("src/sw.js", "utf8");
        const page = bundle["index.html"];
        const version = createHash("sha256")
          .update(
            worker + frame + files.join() + (page?.type === "asset" ? String(page.source) : ""),
          )
          .digest("hex");
        this.emitFile({
          type: "asset",
          fileName: "sw.js",
          source: worker
            .replace("__VERSION__", version.slice(0, 16))
            .replace("__FILES__", JSON.stringify(files))
            .replace("__HEADERS__", JSON.stringify(headers)),
        });
        for (const file of Object.values(bundle)) {
          if (file.type !== "asset" || !file.fileName.endsWith(".wasm")) continue;
          this.emitFile({
            type: "asset",
            fileName: `${file.fileName}.br`,
            // Le niveau 11 gagne 13 % de plus, en quarante secondes.
            source: brotliCompressSync(file.source, {
              params: { [constants.BROTLI_PARAM_QUALITY]: 9, [constants.BROTLI_PARAM_LGWIN]: 24 },
            }),
          });
        }
      },
    },
  };
}

export default defineConfig({
  // Adresses relatives : la même construction vit à la racine d'un agent ou d'un relais,
  // et sous `/app/` sur le site public.
  base: "./",
  plugins: [react(), tailwindcss(), offline()],
  publicDir: PUBLIC,
  server: {
    port: 1430,
    strictPort: true,
    headers: isolated,
    // Vite refuse aussi `*.crt` : les certificats de test des collections de démonstration.
    fs: { deny: [".env", ".env.*", "**/.git/**"] },
  },
  preview: { headers },
  worker: { format: "es" },
  build: {
    target: "es2022",
    // La seconde page reçoit le retour d'une connexion OAuth.
    rolldownOptions: { input: ["index.html", "callback.html"] },
  },
});
