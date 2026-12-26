// Ajoute une version à `versions.json`, d'après les fichiers de son dossier :
//   node versions.mjs versions.json 0.2.0 <dossier>
// `0.2.0-nightly.<date>.<commit>` est une version d'essai : les 7 plus récentes restent,
// les autres sont écrites sur la sortie, une par ligne, pour effacer leur dossier.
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

const VERSION = /^(\d+)\.(\d+)\.(\d+)(?:-nightly\.(\d{8})\.[0-9a-f]{7,})?$/;
const KEPT_NIGHTLY = 7;

/** Une version officielle passe devant ses versions d'essai. */
const order = (version) =>
  VERSION.exec(version)
    .slice(1)
    .map((part) => Number(part ?? Infinity));
const newestFirst = (a, b) => {
  const [x, y] = [order(a.version), order(b.version)];
  const i = x.findIndex((part, at) => part !== y[at]);
  return i < 0 ? 0 : y[i] - x[i];
};

/**
 * `releases`, avec `version` ajoutée. Publiée de nouveau, seuls les systèmes présents dans
 * `dir` sont remplacés : Windows et Linux sont publiés séparément (`publish.yml`).
 */
export function withRelease(releases, version, dir, date) {
  if (!VERSION.test(version)) throw new Error(`version refusée : ${version}`);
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
  if (files.length === 0) throw new Error(`aucun paquet pour ${version} dans ${dir}`);
  const published = releases.find((release) => release.version === version)?.files ?? [];
  const kept = published.filter((old) => !files.some((file) => file.system === old.system));
  const others = releases.filter((release) => release.version !== version);
  const channel = version.includes("-nightly.") ? "nightly" : "stable";
  // Ajoutée en tête : à date égale, la dernière publiée reste devant.
  const all = [{ version, channel, date, files: [...kept, ...files] }, ...others].toSorted(
    newestFirst,
  );
  const nightly = all.filter((release) => release.channel === "nightly").slice(0, KEPT_NIGHTLY);
  return all.filter((release) => release.channel === "stable" || nightly.includes(release));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [file, version, dir] = process.argv.slice(2);
  const { releases } = JSON.parse(readFileSync(file, "utf8"));
  const date = new Date().toISOString().slice(0, 10);
  const next = withRelease(releases, version, dir, date);
  writeFileSync(file, JSON.stringify({ releases: next }));
  for (const old of releases)
    if (!next.some((release) => release.version === old.version)) console.log(old.version);
}
