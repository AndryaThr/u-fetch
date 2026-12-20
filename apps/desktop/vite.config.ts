import solid from "vite-plugin-solid";
import { defineConfig } from "vite";

// Port fixe attendu par `devUrl` dans src-tauri/tauri.conf.json.
export default defineConfig({
  plugins: [solid()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: "es2022" },
});
