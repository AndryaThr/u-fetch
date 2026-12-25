// Mode développement : les collections de démonstration sont là, et répondent.
import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";
import { createServer } from "vite";
import { createTestServer } from "../../../tests/server/src/server.js";
import { enter, erase, root, temporary, visit } from "./harness.mjs";

test("le mode développement installe les collections de démonstration", async () => {
  const dir = temporary();
  const api = createTestServer({ config: { cors: true } });
  const url = await api.listen(0);
  const vite = await createServer({
    root: join(root, "apps/web"),
    configFile: join(root, "apps/web/vite.config.ts"),
    cacheDir: join(dir, "vite"),
    logLevel: "error",
    server: { port: 0, strictPort: false, host: "127.0.0.1" },
  });
  await vite.listen();
  const { context, page, problems } = await visit(dir, "fr-FR");
  try {
    page.setDefaultTimeout(45_000);
    await page.goto(`http://127.0.0.1:${vite.httpServer.address().port}/`);
    await enter(page);
    for (const name of ["1. HTTP", "3. Catalogue de produits", "7. Administration"]) {
      await page.getByText(name).first().waitFor();
    }
    await page.getByText("1. HTTP").first().click();
    await page.getByTestId("tree").getByText("Premiers pas", { exact: true }).click();
    await page.getByTestId("tree").getByText("Santé", { exact: true }).click();
    // Le port du serveur change à chaque essai : l'adresse remplace la variable.
    const address = page.getByLabel("URL", { exact: true });
    await address.fill(`${url}/health`);
    await address.press("Control+Enter");
    await page.getByText("200 OK").first().waitFor();
    assert.deepEqual(problems, []);
  } finally {
    await context.close();
    await vite.close();
    await api.close();
    erase(dir);
  }
});
