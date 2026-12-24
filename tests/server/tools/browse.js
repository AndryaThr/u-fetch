// Ouvre une page dans un navigateur sans fenêtre, à travers un proxy, et affiche
// son titre final. `node browse.js <proxy> <empreinte SPKI de la CA> <url>`.
// Code 3 : aucun navigateur installé.
import { chromium } from "playwright-core";

const [proxy, spki, url] = process.argv.slice(2);
const args = [
  "--proxy-bypass-list=<-loopback>",
  // L'autorité n'est admise que par ce processus : aucun magasin n'est modifié.
  `--ignore-certificate-errors-spki-list=${spki}`,
];

async function launch() {
  for (const channel of [undefined, "chrome", "msedge", "chromium"]) {
    try {
      const executablePath = channel ? undefined : process.env.UF_BROWSER;
      if (channel || executablePath)
        return await chromium.launch({
          headless: true,
          channel,
          executablePath,
          proxy: { server: proxy },
          args,
        });
    } catch (error) {
      if (!/is not found|doesn't exist/.test(error.message)) throw error;
    }
  }
  console.error("aucun navigateur");
  process.exit(3);
}

const browser = await launch();
try {
  const page = await browser.newPage();
  await page.goto(url);
  await page.waitForFunction(() => document.title !== "en cours", undefined, { timeout: 20_000 });
  console.log(await page.title());
} finally {
  await browser.close();
}
