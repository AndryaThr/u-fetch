// Plan 80 : site, application web, administration et `u-fetch-api` sur une même origine,
// avec les en-têtes de `deploy/nginx.conf`. Un feedback de l'application est reçu.
import assert from "node:assert/strict";
import { cpSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { ACCOUNT, start } from "../../docs/scripts/api.mjs";
import { administration } from "../../docs/scripts/build.mjs";
import { erase, root, temporary, visit } from "./harness.mjs";
import { checkOnline } from "./online.mjs";

let dir;
let site;
let w;
/** Chemins demandés à `u-fetch-api` par l'application. */
const calls = [];

before(async () => {
  dir = temporary();
  const dist = join(dir, "site");
  mkdirSync(join(dist, "downloads"), { recursive: true });
  writeFileSync(join(dist, "downloads/versions.json"), '{"releases":[]}');
  writeFileSync(join(dist, "404.html"), "absent");
  cpSync(join(root, "apps/web/dist"), join(dist, "app"), { recursive: true });
  await administration(dist);
  site = await start({ dist });
  w = await visit(dir, "en-US");
  w.context.on("request", (request) => {
    const { pathname } = new URL(request.url());
    if (pathname.startsWith("/api/")) calls.push(pathname);
  });
});

after(async () => {
  await w?.context.close();
  await site?.close();
  erase(dir);
});

test("l'application s'ouvre avec les en-têtes de nginx, puis sans réseau", async () => {
  await checkOnline(w.page, site.base);
});

test("un feedback de l'application arrive dans l'administration", async () => {
  const { page } = w;
  await page.getByRole("button", { name: "Send feedback" }).first().click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Title").fill("Depuis le web");
  await dialog.getByLabel("Message", { exact: true }).fill("Un message écrit dans l'application.");
  await page.waitForTimeout(3_100);
  assert.deepEqual(calls, [], "rien ne part avant « Envoyer »");
  await dialog.getByRole("button", { name: "Send", exact: true }).click();
  const ticket = await dialog.getByText(/^UF-/).textContent();
  await dialog.getByRole("button", { name: "Close" }).last().click();

  await page.goto(`${site.base}/admin/`);
  // La page d'administration vient du serveur, jamais du cache de l'application.
  assert.equal(await page.evaluate(() => navigator.serviceWorker.controller), null);
  await page.getByLabel(/^Email/).fill(ACCOUNT.email);
  await page.getByLabel(/^Password/).fill(ACCOUNT.password);
  await page.keyboard.press("Enter");
  await page.getByRole("navigation").first().waitFor();
  await page.goto(`${site.base}/admin/?view=feedback&ticket=${ticket}`);
  await page.getByText("Un message écrit dans l'application.").waitFor();
  // La session est demandée avant la connexion : le navigateur écrit ce refus attendu.
  assert.deepEqual(
    w.problems.filter((text) => !text.startsWith("console : Failed to load resource")),
    [],
  );
  assert.deepEqual([...w.hosts], [new URL(site.base).host]);
});
