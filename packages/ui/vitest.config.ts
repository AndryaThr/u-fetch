import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    // Une seule instance de graphql-js (ESM) : sans cela, cm6-graphql et ses
    // dépendances chargent la version CommonJS et les `instanceof` échouent.
    alias: [
      {
        find: /^graphql-language-service$/,
        replacement: "graphql-language-service/esm/index.js",
      },
      {
        find: /^graphql$/,
        replacement: "graphql/index.mjs",
      },
    ],
  },
  test: {
    environment: "jsdom",
    // Le contrôle tourne en parallèle de cargo test : marge contre la contention.
    testTimeout: 15_000,
    server: { deps: { inline: ["cm6-graphql", "graphql-language-service"] } },
  },
});
