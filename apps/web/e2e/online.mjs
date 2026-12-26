// Application déployée : elle s'ouvre, isolée, puis marche sans réseau, et son service
// worker ne couvre qu'elle. Après un déploiement : `node online.mjs https://…`.
import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";
import { enter, erase, temporary, visit } from "./harness.mjs";

export async function checkOnline(page, base) {
  await page.goto(`${base}/app/`);
  await enter(page);
  const home = page.getByRole("button", { name: "New collection" }).first();
  await home.waitFor();
  assert.ok(await page.evaluate(() => crossOriginIsolated), "page non isolée");
  const scopes = await page.evaluate(async () => {
    await navigator.serviceWorker.ready;
    const all = await navigator.serviceWorker.getRegistrations();
    return all.map(({ scope }) => new URL(scope).pathname);
  });
  assert.deepEqual(scopes, ["/app/"]);
  const manifest = await page.evaluate(
    async () => (await fetch(document.querySelector("link[rel=manifest]").href)).status,
  );
  assert.equal(manifest, 200, "manifeste de l'application installable");
  await page.context().setOffline(true);
  await page.reload();
  await home.waitFor();
  await page.context().setOffline(false);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const dir = temporary();
  const { context, page } = await visit(dir, "en-US");
  try {
    await checkOnline(page, new URL(process.argv[2]).origin);
    console.log("l'application en ligne s'ouvre, isolée, et marche sans réseau");
  } finally {
    await context.close();
    erase(dir);
  }
}
