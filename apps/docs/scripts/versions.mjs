// Ajoute une version à `versions.json`, d'après les fichiers de son dossier :
//   node versions.mjs versions.json 0.2.0 <dossier>
import { readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

/** Noms donnés par `xtask/src/package.rs` ; un autre fichier n'est pas proposé. */
const KINDS = [
  [/^u-fetch-.+-setup\.exe$/, "windows", "installer"],
  [/^u-fetch-.+\.msi$/, "windows", "msi"],
  [/^u-fetch-.+-windows-x64-portable\.zip$/, "windows", "portable"],
  [/^ufetch-cli-.+-windows-x64\.zip$/, "windows", "cli"],
  [/^u-fetch_.+_amd64\.deb$/, "linux", "deb"],
  [/^u-fetch-.+\.x86_64\.rpm$/, "linux", "rpm"],
  [/^u-fetch-.+-x86_64\.AppImage$/, "linux", "appimage"],
  [/^u-fetch-.+-linux-x64\.tar\.gz$/, "linux", "archive"],
  [/^ufetch-cli-.+-linux-x64-musl\.tar\.gz$/, "linux", "cli"],
];

const order = (version) => version.split(".").map(Number);
const newestFirst = (a, b) => {
  const [x, y] = [order(a.version), order(b.version)];
  return y[0] - x[0] || y[1] - x[1] || y[2] - x[2];
};

/** `releases`, avec `version` ajoutée, ou remplacée si elle est publiée de nouveau. */
export function withRelease(releases, version, dir, date) {
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error(`version refusée : ${version}`);
  const names = readdirSync(dir);
  const files = KINDS.flatMap(([pattern, system, kind]) =>
    names
      .filter((name) => pattern.test(name) && name.includes(version))
      .map((name) => {
        const path = join(dir, name);
        const sha256 = createHash("sha256").update(readFileSync(path)).digest("hex");
        return { name, system, kind, size: statSync(path).size, sha256 };
      }),
  );
  for (const system of ["windows", "linux"])
    if (!files.some((file) => file.system === system))
      throw new Error(`aucun paquet ${system} pour ${version} dans ${dir}`);
  const others = releases.filter((release) => release.version !== version);
  return [...others, { version, channel: "stable", date, files }].toSorted(newestFirst);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [file, version, dir] = process.argv.slice(2);
  const { releases } = JSON.parse(readFileSync(file, "utf8"));
  const date = new Date().toISOString().slice(0, 10);
  writeFileSync(file, JSON.stringify({ releases: withRelease(releases, version, dir, date) }));
}
