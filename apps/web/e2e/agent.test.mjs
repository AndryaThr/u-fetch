// Critères du plan 67 : la version web fait par l'agent ce que fait le bureau.
import assert from "node:assert/strict";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { createTestServer } from "../../../tests/server/src/server.js";
import { world } from "./harness.mjs";

let w;
let server;
let url;

before(async () => {
  server = createTestServer();
  url = await server.listen(0, "127.0.0.1");
  w = await world();
  const shop = join(w.dir, "shop");
  mkdirSync(join(shop, "collection"), { recursive: true });
  writeFileSync(join(shop, "ufetch.yaml"), "format: 1\nid: C1\nname: Shop\n");
  writeFileSync(
    join(shop, "collection/list.req.yaml"),
    `format: 1\nid: R1\nname: Liste\nmethod: GET\nurl: "${url}/anything/orders"\n`,
  );
});

after(async () => {
  await w?.close();
  await server?.close();
});

test("sans jeton, la page demande celui de l'agent et dit s'il est refusé", async () => {
  const { page, agent } = w;
  await page.goto(agent.url);
  const token = page.getByLabel("Jeton");
  await token.fill("faux");
  await page.keyboard.press("Enter");
  await page.getByRole("alert").waitFor();
  await token.fill(agent.token);
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "New collection" }).waitFor();
});

test("le lien de l'agent ouvre l'application et cache le jeton", async () => {
  const { page, agent } = w;
  await page.goto("about:blank");
  await page.evaluate(() => sessionStorage?.clear()).catch(() => {});
  await page.goto(agent.link);
  await page.getByRole("button", { name: "New collection" }).waitFor();
  assert.ok(!page.url().includes(agent.token), page.url());
});

test("un dossier se choisit par son chemin, et une requête part", async () => {
  const { page, dir } = w;
  await page.getByRole("button", { name: "Add folder" }).click();
  const path = page.getByLabel("Folder path");
  await path.fill(join(dir, "absent"));
  await page.getByRole("button", { name: "Choose" }).click();
  await page.getByRole("alert").waitFor();
  await path.fill(join(dir, "shop"));
  await page.getByRole("button", { name: "Choose" }).click();
  await page.getByText("Shop", { exact: true }).first().dblclick();
  await page.getByRole("treeitem", { name: /Liste/ }).click();
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await page.getByText("200", { exact: false }).first().waitFor();
  await page.getByText("/anything/orders").last().waitFor();
});

test("un fichier enregistré arrive dans les téléchargements", async () => {
  const { page } = w;
  await page.getByRole("button", { name: "Start" }).first().click();
  await page.getByRole("button", { name: "All collections" }).click();
  const [download] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("menuitem", { name: "Export list" }).click(),
  ]);
  assert.match(readFileSync(await download.path(), "utf8"), /Shop/);
});

test("aucun hôte étranger, aucune erreur ; l'arrêt de l'agent est signalé", async () => {
  const { page, problems, agent, hosts } = w;
  assert.deepEqual(problems, []);
  assert.deepEqual([...hosts], [new URL(agent.url).host]);
  w.stopAgent();
  await page.getByText("Connection to the agent lost").waitFor();
});
