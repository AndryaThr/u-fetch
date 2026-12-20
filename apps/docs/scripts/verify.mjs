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
  "downloads/index.html",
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
  const htmlFiles = files(dist).filter((file) => file.endsWith(".html"));
  for (const file of htmlFiles) {
    const html = readFileSync(file, "utf8");
    for (const match of html.matchAll(/href="([^"]+)"/g)) {
      const target = match[1];
      if (!target.startsWith("/") || target.startsWith("//")) continue;
      links += 1;
      const path = target.split("#")[0].split("?")[0];
      const candidate = path.endsWith("/") ? join(dist, path, "index.html") : join(dist, path);
      if (!existsSync(candidate))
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
