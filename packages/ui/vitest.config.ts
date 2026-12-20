import solid from "vite-plugin-solid";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [solid()],
  test: {
    environment: "jsdom",
    // Le contrôle tourne en parallèle de cargo test : marge contre la contention.
    testTimeout: 15_000,
  },
});
