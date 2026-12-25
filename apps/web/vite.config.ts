import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  // Icônes et manifeste de l'application installable (`cargo xtask icons`).
  publicDir: "../../assets/generated/pwa",
  server: { port: 1430, strictPort: true },
  build: { target: "es2022" },
});
