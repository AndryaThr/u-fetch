import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// Administration du site (plan 80) : page à part, sans le cœur de l'application ni son
// service worker. `apps/docs/scripts/build.mjs` la copie dans `/admin/`.
export default defineConfig({
  root: import.meta.dirname,
  base: "/admin/",
  publicDir: false,
  plugins: [react(), tailwindcss()],
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
});
