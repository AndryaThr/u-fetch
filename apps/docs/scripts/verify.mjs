import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { pathToFileURL } from "node:url";

export const LANGS = ["en", "fr", "es"];
const REQUIRED = [
  "index.html",
  "404.html",
  "sitemap.xml",
  "robots.txt",
  "og-image.png",
  "favicon.svg",
  "favicon.ico",
  "search.json",
  "docs/format/index.html",
  "docs/format-reference/index.html",
  "docs/getting-started.md",
  "docs/browser-limits/index.html",
  "downloads/index.html",
  "feedback/index.html",
  "downloads/versions.json",
  "legal/terms/index.html",
  "legal/privacy/index.html",
  "legal/licenses/index.html",
  "fr/index.html",
  "es/index.html",
];

function files(dir) {
  const out = [];
  const walk = (current) => {
    for (const entry of readdirSync(current)) {
      const path = join(current, entry);
      if (statSync(path).isDirectory()) walk(path);
      else out.push(path);
    }
  };
  walk(dir);
  return out;
}

/** Vérifie le site construit : fichiers clés, liens internes, schémas identiques. */
export function verifyDist(dist, root) {
  const missing = REQUIRED.filter((file) => !existsSync(join(dist, file)));
  if (missing.length) throw new Error(`fichiers manquants : ${missing.join(", ")}`);
  const schemas = join(root, "schemas");
  for (const name of readdirSync(schemas)) {
    if (!name.endsWith(".schema.json")) continue;
    const source = readFileSync(join(schemas, name));
    const copy = join(dist, "schemas", name);
    if (!existsSync(copy) || !source.equals(readFileSync(copy))) {
      throw new Error(`schéma copié différent : ${name}`);
    }
  }
  if (
    existsSync(join(root, "schemas", "profile.schema.json")) &&
    !existsSync(join(dist, "schemas", "profile.schema.json"))
  ) {
    throw new Error("profile.schema.json existe mais n'est pas publié");
  }
  let links = 0;
  // L'application web et l'administration ont leurs propres tests.
  const app = join(dist, "app");
  const others = [app, join(dist, "admin")];
  const htmlFiles = files(dist).filter(
    (file) => file.endsWith(".html") && !others.some((dir) => file.startsWith(dir)),
  );
  const pages = new Map(htmlFiles.map((file) => [file, readFileSync(file, "utf8")]));
  for (const [file, html] of pages) {
    for (const match of html.matchAll(/(?:href|src)="([^"]+)"/g)) {
      const target = match[1];
      if (/^(?:[a-z][a-z+.-]*:|\/\/)/.test(target)) continue;
      if (target === "/app/" && !existsSync(app)) continue;
      // Paquets : déposés sur le serveur par la publication, pas par cette construction.
      if (/^\/downloads\/[^/]+\/.+/.test(target)) continue;
      links += 1;
      const [path, anchor] = target.split("?")[0].split("#");
      const candidate = !path
        ? file
        : path.endsWith("/")
          ? join(dist, path, "index.html")
          : join(dist, path);
      const known = path === "" || (path.startsWith("/") && existsSync(candidate));
      if (!known || (anchor && !pages.get(candidate)?.includes(`id="${decodeURI(anchor)}"`)))
        throw new Error(`lien interne cassé dans ${relative(dist, file)} : ${target}`);
    }
  }
  return { files: files(dist).length, links };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const dist = process.argv[2];
  const root = process.argv[3] ?? ".";
  const report = verifyDist(dist, root);
  console.log(`vérifié : ${report.files} fichiers, ${report.links} liens`);
}
