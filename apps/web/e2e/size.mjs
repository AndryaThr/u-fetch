// Poids de ce que la page charge : `node e2e/size.mjs`. Compte les fichiers reçus de
// l'ouverture jusqu'à une requête HTTP envoyée, bruts puis compressés (brotli).
import { join } from "node:path";
import { brotliCompressSync, constants } from "node:zlib";
import { enter, erase, root, temporary, visit } from "./harness.mjs";
import { api, hosting } from "./servers.mjs";

const dir = temporary();
const site = await hosting(join(root, "apps/web/dist"), "/app/");
const server = await api();
const { context, page } = await visit(dir, "en-US");
const files = new Map();
context.on("response", (response) => {
  const { pathname, port } = new URL(response.url());
  if (port !== String(site.port) || files.has(pathname)) return;
  files.set(
    pathname,
    response.body().catch(() => Buffer.alloc(0)),
  );
});
const total = async (label) => {
  const kinds = {};
  for (const [name, body] of files) {
    const kind = name.split(".").at(-1);
    const raw = await body;
    const packed = brotliCompressSync(raw, { params: { [constants.BROTLI_PARAM_QUALITY]: 5 } });
    const sum = (kinds[kind] ??= { files: 0, raw: 0, brotli: 0 });
    sum.files++;
    sum.raw += raw.length;
    sum.brotli += packed.length;
  }
  console.log(label);
  console.table(kinds);
};
try {
  await page.goto(`http://127.0.0.1:${site.port}/app/`);
  await enter(page);
  await page.getByRole("button", { name: "New collection" }).first().click();
  const dialog = page.getByRole("dialog");
  await total("ouverture");
  await dialog.locator("input").first().fill("Shop");
  await dialog.getByRole("button", { name: "Browse…" }).click();
  await page.getByRole("button", { name: "In the browser" }).click();
  await page.getByLabel("Folder name").fill("work");
  await page.keyboard.press("Enter");
  await dialog.getByRole("button", { name: "Create" }).click();
  await page.getByText("/collections/work/shop").first().waitFor();
  await page.getByRole("button", { name: "New request" }).click();
  await page.getByRole("menuitem", { name: "New request" }).click();
  const name = page.getByRole("tree").getByRole("textbox");
  await name.fill("Orders");
  await name.press("Enter");
  await name.waitFor({ state: "detached" });
  await page.getByRole("treeitem").last().click();
  await page.getByLabel("URL", { exact: true }).fill(`http://127.0.0.1:${server.port}/open/orders`);
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await page.getByText("200", { exact: false }).first().waitFor();
  await page.waitForTimeout(500);
  await total("première requête envoyée");
} finally {
  await context.close();
  await site.close();
  await server.close();
  erase(dir);
}
