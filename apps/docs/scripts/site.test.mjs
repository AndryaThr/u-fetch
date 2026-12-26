// Site construit puis visité dans un navigateur sans fenêtre : avec et sans JavaScript, en
// clair et en sombre, sur un grand et un petit écran.
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test, { after, before } from "node:test";
import { chromium } from "playwright-core";
import { build, DOCS, server as render } from "./build.mjs";
import { serve } from "./serve.mjs";

const axe = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
const file = (name, system, kind) => ({
  name,
  system,
  kind,
  size: 30_000_000,
  sha256: "ab".repeat(32),
});
const RELEASES = ["0.2.0", "0.1.0"].map((version) => ({
  version,
  channel: "stable",
  date: "2026-01-02",
  files: [
    file(`u-fetch-${version}-setup.exe`, "windows", "installer"),
    file(`u-fetch_${version}_amd64.deb`, "linux", "deb"),
  ],
}));

const dist = mkdtempSync(join(tmpdir(), "uf-site-"));
let server, browser, base;
const problems = [];

async function open(path, options = {}) {
  const context = await browser.newContext({
    viewport: { width: 1440, height: 900 },
    baseURL: base,
    ...options,
  });
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  const page = await context.newPage();
  page.setDefaultTimeout(10_000);
  page.on("pageerror", (error) => problems.push(`${path} : ${error.message}`));
  page.on("console", (message) => {
    // Ici `u-fetch-api` ne tourne pas : le site marche sans lui, seule sa réponse manque.
    if (message.type() === "error" && !message.location().url.startsWith(`${base}/api/`))
      problems.push(`${path} : ${message.text()}`);
  });
  page.on("request", (request) => {
    const url = request.url();
    if (!url.startsWith(base) && !url.startsWith("data:")) problems.push(`${path} appelle ${url}`);
  });
  await page.goto(path);
  await page.waitForLoadState("networkidle");
  return page;
}

before(async () => {
  await build({ dist, releases: RELEASES });
  server = await serve(0, dist);
  base = `http://localhost:${server.address().port}`;
  for (const channel of ["chrome", "msedge", "chromium"])
    browser ??= await chromium.launch({ channel }).catch(() => undefined);
  assert.ok(browser, "aucun navigateur installé");
});
after(async () => {
  await browser?.close();
  server?.close();
  rmSync(dist, { recursive: true, force: true });
});

test("les trois langues ont les mêmes pages", async () => {
  const { contentFiles } = await render();
  const [en, fr, es] = ["en", "fr", "es"].map((lang) => contentFiles(join(DOCS, "content"), lang));
  assert.ok(en.length > 40);
  assert.deepEqual(fr, en);
  assert.deepEqual(es, en);
});

test("sans JavaScript, tout se lit", async () => {
  const page = await open("/docs/getting-started/", { javaScriptEnabled: false });
  assert.equal(await page.locator(".step").count(), 6);
  for (const step of await page.locator(".step").all()) assert.ok(await step.isVisible());
  // Les onglets sont des sections titrées.
  assert.ok(await page.getByText("Linux", { exact: true }).first().isVisible());
  await page.getByRole("navigation", { name: "Documentation" }).getByText("Installation").waitFor();
  await page.context().close();
});

test("en-tête : navigation, langue, thème gardé, recherche", async () => {
  const page = await open("/docs/variables/");
  await page.getByRole("button", { name: /Language/ }).click();
  await page.getByRole("menuitem", { name: "Français" }).click();
  await page.waitForURL("**/fr/docs/variables/");
  await page.getByRole("button", { name: "Thème" }).click();
  await page.getByRole("menuitemradio", { name: "Sombre" }).click();
  await page.keyboard.press("Escape");
  const mode = () => page.locator("html").getAttribute("data-mode");
  assert.equal(await mode(), "dark");
  await page.getByRole("link", { name: "Téléchargements" }).first().click();
  await page.waitForURL("**/fr/downloads/");
  assert.equal(await mode(), "dark");
  await page.keyboard.press("Control+K");
  await page.getByRole("combobox").fill("trousseau");
  await page.getByRole("option").first().waitFor();
  await page.keyboard.press("Enter");
  await page.waitForURL("**/fr/docs/**");
  await page.context().close();
});

test("documentation : sommaire, page suivante, menu replié, retour en haut", async () => {
  const page = await open("/docs/variables/");
  const toc = page.getByRole("navigation", { name: "On this page" });
  await toc.getByRole("link").nth(2).click();
  await toc.locator("[aria-current]").waitFor();
  const title = await toc.getByRole("link").nth(2).textContent();
  assert.equal(await toc.locator("[aria-current]").textContent(), title);
  await page.getByRole("link", { name: "Back to top" }).click();
  await page.waitForFunction(() => scrollY === 0);
  await page.locator("[data-collapse]").click();
  assert.equal(await page.locator("[data-collapse]").getAttribute("aria-expanded"), "false");
  await page.reload();
  assert.equal(await page.locator("[data-collapse]").getAttribute("aria-expanded"), "false");
  await page.locator("a[rel=next]").click();
  await page.waitForURL("**/docs/authentication/");
  await page.locator("a[rel=prev]").click();
  await page.waitForURL("**/docs/variables/");
  await page.context().close();
});

test("tutoriel : étapes cochées et gardées, onglets, copies", async () => {
  const page = await open("/docs/getting-started/");
  await page.getByRole("checkbox").first().check();
  assert.equal(await page.locator("[data-count]").textContent(), "1 / 6");
  assert.equal(await page.locator(".steps details").first().getAttribute("open"), null);
  await page.reload();
  assert.equal(await page.locator("[data-count]").textContent(), "1 / 6");
  await page.locator("[data-reset]").click();
  assert.equal(await page.locator("[data-count]").textContent(), "0 / 6");
  const tab = page.getByRole("tab").nth(1);
  await page.getByRole("tab").first().press("ArrowRight");
  assert.equal(await tab.getAttribute("aria-selected"), "true");
  const pasted = () => page.evaluate(() => navigator.clipboard.readText());
  await page.locator("[data-copy]:visible").first().click();
  const code = await page.locator("figure:visible code").first().textContent();
  assert.equal((await pasted()).replaceAll("\r\n", "\n"), code);
  await page.getByRole("button", { name: "Copy as Markdown" }).click();
  await page.getByText("Copied").first().waitFor();
  assert.match(await pasted(), /^# /m);
  await page.context().close();
});

test("petit écran : le menu mène aux pages, rien ne déborde", async () => {
  const viewport = { width: 390, height: 844 };
  for (const path of ["/", "/docs/web/", "/docs/plugin-guide/", "/downloads/", "/legal/privacy/"]) {
    const page = await open(path, { viewport });
    const over = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
    assert.ok(over <= 0, `${path} déborde de ${over} px`);
    await page.context().close();
  }
  const page = await open("/", { viewport });
  await page.getByRole("button", { name: "Menu" }).click();
  await page.getByRole("dialog").getByRole("link", { name: "Documentation" }).click();
  await page.waitForURL("**/docs/getting-started/");
  await page.context().close();
});

test("téléchargements : le système du visiteur d'abord, empreintes, anciennes versions", async () => {
  const linux = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/140 Safari/537.36";
  const page = await open("/downloads/", { userAgent: linux });
  const first = page.locator("[data-systems]").first().locator("section").first();
  assert.equal(await first.getAttribute("data-system"), "linux");
  await first.getByText("ab".repeat(32)).waitFor();
  assert.equal(
    await first.getByRole("link").first().getAttribute("href"),
    "/downloads/0.2.0/u-fetch_0.2.0_amd64.deb",
  );
  await page.getByText("Older versions").waitFor();
  await page.context().close();
});

test("accessibilité, en clair et en sombre", async () => {
  const found = [];
  for (const colorScheme of ["light", "dark"])
    for (const path of [
      "/",
      "/fr/",
      "/docs/getting-started/",
      "/docs/plugin-guide/",
      "/docs/format-reference/",
      "/downloads/",
      "/legal/terms/",
      "/legal/privacy/",
      "/legal/licenses/",
    ]) {
      const page = await open(path, { colorScheme, reducedMotion: "reduce" });
      await page.evaluate(axe);
      const violations = await page.evaluate(async () => {
        const { violations: list } = await globalThis.axe.run(document);
        return list.map(({ id, nodes }) => `${id} : ${nodes.map((node) => node.html).join(" ; ")}`);
      });
      found.push(...violations.map((one) => `${colorScheme} ${path} ${one}`));
      await page.context().close();
    }
  assert.deepEqual(found, []);
});

test("aucune erreur, aucun appel hors du site", () => assert.deepEqual(problems, []));
