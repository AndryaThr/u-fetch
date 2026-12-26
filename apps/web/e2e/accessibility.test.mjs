// Audit du plan 65 : chaque écran rendu par un vrai navigateur, en clair et en
// sombre, passe `axe-core` (contrastes compris, que jsdom ne calcule pas).
import assert from "node:assert/strict";
import { cpSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { root, world } from "./harness.mjs";

const axe = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
const TOOLS = [
  "Variables and environments",
  "Run collection",
  "History",
  "Cookies",
  "OAuth 2 tokens",
  "Git",
  "Diagnostics",
  "Watch mode",
  "Load test",
  "Specifications",
  "Capture proxy",
  "Plugins",
  "Assistant",
];

let w;

before(async () => {
  w = await world();
  // Un fichier de chaque type : tous les éditeurs s'ouvrent.
  cpSync(join(root, "crates/uf-store/tests/canonical"), join(w.dir, "shop"), { recursive: true });
  await w.page.goto(w.agent.link);
});

after(() => w?.close());

/** Violations de l'écran affiché, dans les deux thèmes. */
async function audit(page, screen) {
  const found = [];
  for (const colorScheme of ["light", "dark"]) {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await page.waitForTimeout(50);
    if (!(await page.evaluate(() => "axe" in globalThis))) await page.evaluate(axe);
    const violations = await page.evaluate(async () => {
      const { violations: list } = await globalThis.axe.run(document, {
        resultTypes: ["violations"],
      });
      return list.flatMap(({ id, nodes }) =>
        nodes
          // Une poignée entre deux zones n'appartient à aucune des deux.
          .filter(
            (node) =>
              id !== "region" || document.querySelector(node.target[0])?.role !== "separator",
          )
          .map((node) => `${id} ${node.target.join(" ")} ${node.any[0]?.message ?? ""}`),
      );
    });
    found.push(...violations.map((text) => `${screen} [${colorScheme}] ${text}`));
  }
  return found;
}

test("écran d'accueil et ajout d'un dossier", async () => {
  const { page, dir } = w;
  await page.getByRole("button", { name: "Add folder" }).waitFor();
  const found = await audit(page, "accueil");
  await page.getByRole("button", { name: "Add folder" }).click();
  found.push(...(await audit(page, "choix du dossier")));
  await page.getByLabel("Folder path").fill(join(dir, "shop"));
  await page.keyboard.press("Enter");
  await page.getByText("Mon API", { exact: true }).first().dblclick();
  await page.getByRole("treeitem").first().waitFor();
  found.push(...(await audit(page, "collection")));
  assert.deepEqual(found, []);
});

test("chaque élément de la collection", async () => {
  const { page } = w;
  const tree = page.getByRole("tree");
  await tree.focus();
  for (let closed; ;) {
    closed = page.locator('[role=treeitem][aria-expanded="false"]').first();
    if (!(await closed.count())) break;
    await closed.click();
  }
  const names = await page
    .locator("[role=treeitem]:not([aria-expanded])")
    .evaluateAll((items) => items.map((item) => item.id || item.textContent));
  assert.ok(names.length > 10, names.join(", "));
  const found = [];
  for (let index = 0; index < names.length; index += 1) {
    await page.locator("[role=treeitem]:not([aria-expanded])").nth(index).click();
    await page.getByRole("tabpanel").getByRole("heading", { level: 1 }).first().waitFor();
    found.push(...(await audit(page, names[index])));
    const sections = page.getByRole("tabpanel").getByRole("tab");
    for (let i = 1; i < (await sections.count()); i += 1) {
      const name = await sections.nth(i).textContent();
      await sections.nth(i).click();
      found.push(...(await audit(page, `${names[index]} > ${name}`)));
    }
  }
  assert.deepEqual(found, []);
});

test("chaque section du panneau latéral", async () => {
  const { page } = w;
  await page.locator("[role=treeitem]").filter({ hasText: "Get user" }).click();
  await page.keyboard.press("Control+Alt+B");
  const panel = page.getByRole("complementary", { name: "Side panel" });
  const found = [];
  const sections = panel.getByRole("tab");
  await sections.nth(3).waitFor();
  for (let i = 0; i < (await sections.count()); i += 1) {
    await sections.nth(i).click();
    await page.waitForTimeout(400);
    found.push(...(await audit(page, `panneau > ${await sections.nth(i).textContent()}`)));
  }
  await panel.getByRole("tab", { name: /^Notes/ }).click();
  await panel.getByRole("button", { name: "New note" }).click();
  await panel.getByRole("textbox", { name: "New note" }).waitFor();
  found.push(...(await audit(page, "panneau > nouvelle note")));
  await page.setViewportSize({ width: 800, height: 700 });
  found.push(...(await audit(page, "panneau par-dessus")));
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.keyboard.press("Control+Alt+B");
  assert.deepEqual(found, []);
});

test("chaque outil, ouvert au clavier par la palette", async () => {
  const { page } = w;
  const found = [];
  for (const tool of TOOLS) {
    await page.keyboard.press("Control+K");
    await page.getByRole("combobox").last().fill(tool);
    await page.getByRole("option", { name: tool }).first().waitFor();
    if (tool === TOOLS[0]) found.push(...(await audit(page, "palette")));
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog");
    await dialog.waitFor();
    await page.waitForTimeout(300);
    assert.ok(
      await dialog.evaluate((element) => element.contains(document.activeElement)),
      `${tool} : le focus entre dans le dialogue`,
    );
    found.push(...(await audit(page, tool)));
    await page.keyboard.press("Escape");
    await dialog.waitFor({ state: "detached" });
  }
  assert.deepEqual(found, []);
});

test("tous les paramètres", async () => {
  const { page } = w;
  await page.keyboard.press("Control+,");
  await page.getByRole("heading", { level: 1, name: "Settings" }).waitFor();
  const found = [];
  const pages = page.getByRole("navigation", { name: "Settings" }).getByRole("button");
  for (let index = (await pages.count()) - 1; index >= 0; index -= 1) {
    await pages.nth(index).click();
    found.push(...(await audit(page, `paramètres > ${await pages.nth(index).textContent()}`)));
  }
  // La première page, « Apparence », est la dernière visitée.
  await page.getByRole("button", { name: "Edit the schemes" }).click();
  await page.getByLabel("Hexadecimal value for Accent", { exact: true }).waitFor();
  found.push(...(await audit(page, "éditeur de schémas")));
  await page.getByRole("button", { name: "Color picker for Accent", exact: true }).focus();
  await page.keyboard.press("Escape");
  for (const style of ["Cards", "Soft", "Outline", "Sharp"]) {
    await page.getByRole("radio", { name: style }).click({ force: true });
    found.push(...(await audit(page, `style ${style}`)));
  }
  assert.deepEqual(found, []);
});
