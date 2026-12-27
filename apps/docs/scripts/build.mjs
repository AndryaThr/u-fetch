// Construit le site : styles et script, puis chaque page en HTML dans les trois langues.
// `--app` ajoute l'application web dans `/app/` (son cœur vient de `cargo xtask web-core`).
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { build as vite } from "vite";
import { formatReference } from "./format.mjs";
import { verifyDist } from "./verify.mjs";

export const DOCS = join(dirname(fileURLToPath(import.meta.url)), "..");
export const ROOT = join(DOCS, "..", "..");
export const DIST = join(DOCS, "dist");
const MEDIA = join(DOCS, "media");

/** Rendu des pages, compilé depuis `src/server.tsx`. */
export async function server() {
  await vite({ root: DOCS, build: { ssr: "src/server.tsx" } });
  return import(
    `${pathToFileURL(join(DOCS, "node_modules/.cache/server/server.js"))}?${Date.now()}`
  );
}

/** Versions publiées ; `releases` : un autre fichier que celui du dépôt. */
const versions = (path = process.env.VERSIONS ?? join(DOCS, "downloads", "versions.json")) =>
  JSON.parse(readFileSync(path, "utf8")).releases;

/** Page d'administration, dans `/admin/` : ni le cœur, ni le service worker de `/app/`. */
export async function administration(dist) {
  const admin = join(ROOT, "apps", "web", "admin");
  await vite({ configFile: join(admin, "vite.config.ts"), logLevel: "warn" });
  cpSync(join(admin, "dist"), join(dist, "admin"), { recursive: true });
}

export async function build({ app = false, dist = DIST, releases = versions() } = {}) {
  rmSync(dist, { recursive: true, force: true });
  mkdirSync(dist, { recursive: true });
  await vite({ root: DOCS, build: { outDir: dist } });
  const manifest = JSON.parse(readFileSync(join(dist, "manifest.json"), "utf8"));
  rmSync(join(dist, "manifest.json"));
  const entry = manifest["src/client.tsx"];
  const font = Object.values(manifest).find(({ file }) => /inter-latin-wght/.test(file)) ?? {
    file: entry.assets.find((file) => /inter-latin-wght/.test(file)),
  };
  const { render, SHOTS, LANGS } = await server();
  const pages = render({
    content: join(DOCS, "content"),
    format: (lang) => formatReference(lang, ROOT),
    releases,
    size: JSON.parse(readFileSync(join(MEDIA, "size.json"), "utf8")),
    assets: {
      script: `/${entry.file}`,
      css: entry.css.map((file) => `/${file}`),
      font: `/${font.file}`,
    },
  });
  for (const [file, text] of pages) {
    const path = join(dist, file);
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, text);
  }
  for (const lang of LANGS)
    for (const shot of SHOTS)
      for (const mode of ["light", "dark"]) {
        const file = join(lang, `${shot}-${mode}.webp`);
        cpSync(join(MEDIA, file), join(dist, "media", file));
      }
  const site = join(ROOT, "assets", "generated", "site");
  for (const icon of ["favicon.svg", "favicon.ico", "apple-touch-icon.png"])
    cpSync(join(site, icon), join(dist, icon));
  for (const lang of LANGS)
    cpSync(
      join(site, `og-image.${lang}.png`),
      join(dist, lang === "en" ? "og-image.png" : `og-image.${lang}.png`),
    );
  const origin = /rel="canonical" href="(.*?)\/"/.exec(pages.get("index.html"))[1];
  writeFileSync(
    join(dist, "robots.txt"),
    `User-agent: *\nAllow: /\nDisallow: /admin/\nDisallow: /api/\nSitemap: ${origin}/sitemap.xml\n`,
  );
  const urls = [...pages.keys()]
    .filter((file) => file.endsWith("index.html"))
    .map((file) => `<url><loc>${origin}/${file.replace(/index\.html$/, "")}</loc></url>`);
  writeFileSync(
    join(dist, "sitemap.xml"),
    `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">${urls.join("")}</urlset>\n`,
  );
  writeFileSync(join(dist, "downloads", "versions.json"), JSON.stringify({ releases }));
  // Liste des composants tiers, la même que dans les paquets.
  execFileSync("cargo", ["xtask", "licenses"], { cwd: ROOT, stdio: "ignore" });
  cpSync(join(ROOT, "target/package/THIRD-PARTY.txt"), join(dist, "third-party.txt"));
  // Licences d'u-fetch, citées par la page des licences : le dépôt n'est pas public.
  for (const name of ["LICENSE-MIT", "LICENSE-APACHE"]) {
    cpSync(join(ROOT, name), join(dist, `${name}.txt`));
  }
  cpSync(join(ROOT, "schemas"), join(dist, "schemas"), { recursive: true });
  if (app) {
    const web = join(ROOT, "apps", "web");
    if (!existsSync(join(web, "src/core/uf_core_wasm.wasm")))
      throw new Error("cœur absent : lancer d'abord `cargo xtask web-core`");
    await vite({ root: web, logLevel: "warn" });
    cpSync(join(web, "dist"), join(dist, "app"), { recursive: true });
    await administration(dist);
  }
  const report = verifyDist(dist, ROOT);
  console.log(
    `site : ${report.files} fichiers, ${report.links} liens internes vérifiés → ${relative(ROOT, dist)}`,
  );
  return report;
}

if (process.argv[1] === fileURLToPath(import.meta.url))
  await build({ app: process.argv.includes("--app") });
