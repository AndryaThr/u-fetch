import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// `scripts/build.mjs` s'en sert deux fois : le script et les styles de la page, puis
// `src/server.tsx`, qui écrit le HTML.
export default defineConfig(({ isSsrBuild }) => ({
  plugins: [react(), ...(isSsrBuild ? [] : [tailwindcss()])],
  publicDir: false,
  logLevel: "warn",
  ssr: { noExternal: true, external: ["react", "react-dom"] },
  build: isSsrBuild
    ? { outDir: "node_modules/.cache/server", minify: false }
    : {
        outDir: "dist",
        emptyOutDir: false,
        assetsDir: "assets",
        manifest: "manifest.json",
        target: "es2022",
        rolldownOptions: { input: "src/client.tsx" },
      },
}));
