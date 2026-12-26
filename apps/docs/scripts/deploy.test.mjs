// Fichiers de déploiement : liste des versions, numéros suivis par release-please, et mise
// à jour du serveur avec retour en arrière, rejouée dans un dossier temporaire.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { ROOT } from "./build.mjs";
import { headersOf } from "./serve.mjs";
import { withRelease } from "./versions.mjs";

const read = (path) => readFileSync(join(ROOT, path), "utf8");

function temporary(t) {
  const dir = mkdtempSync(join(tmpdir(), "uf-deploy-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}

test("les en-têtes de nginx suivent la partie du site", () => {
  const site = headersOf("/docs/requests/");
  assert.equal(site["cache-control"], "no-cache");
  assert.equal(site["cross-origin-embedder-policy"], undefined);
  assert.match(headersOf("/assets/a-1.js")["cache-control"], /immutable/);
  assert.match(headersOf("/app/assets/a-1.js")["cache-control"], /immutable/);
  const app = headersOf("/app/");
  assert.equal(app["cross-origin-opener-policy"], "same-origin");
  assert.equal(app["cross-origin-embedder-policy"], "require-corp");
  assert.equal(headersOf("/app/sw.js")["cache-control"], "no-cache");
  assert.equal(headersOf("/app/frame.html")["content-security-policy"], "sandbox allow-scripts");
  const admin = headersOf("/admin/");
  assert.match(admin["content-security-policy"], /default-src 'none'.*frame-ancestors 'none'/);
  assert.equal(admin["cache-control"], "no-store");
  assert.equal(admin["x-robots-tag"], "noindex, nofollow");
  for (const headers of [site, app, admin]) {
    assert.equal(headers["x-content-type-options"], "nosniff");
    assert.match(headers["strict-transport-security"], /max-age/);
  }
});

test("une version publiée s'ajoute à la liste, sans doublon", (t) => {
  const dir = temporary(t);
  const names = [
    "u-fetch-0.10.0-setup.exe",
    "u-fetch-0.10.0.msi",
    "u-fetch-0.10.0-windows-x64-portable.zip",
    "u-fetch-web-0.10.0.zip",
    "u-fetch_0.10.0_amd64.deb",
    "u-fetch-0.10.0.x86_64.rpm",
    "u-fetch-0.10.0-x86_64.AppImage",
    "u-fetch-0.10.0-linux-x64.tar.gz",
    "ufetch-cli-0.10.0-linux-x64-musl.tar.gz",
    "ufetch-cli-0.10.0-windows-x64.zip",
    "SHA256SUMS",
  ];
  for (const name of names) writeFileSync(join(dir, name), "abc");
  const old = [{ version: "0.9.0", channel: "stable", date: "2026-01-01", files: [] }];
  const once = withRelease(old, "0.10.0", dir, "2026-01-02");
  assert.deepEqual(
    once.map(({ version }) => version),
    ["0.10.0", "0.9.0"],
  );
  const kinds = once[0].files.map(({ kind }) => kind);
  assert.deepEqual(kinds.toSorted(), [
    "appimage",
    "archive",
    "cli",
    "cli",
    "deb",
    "installer",
    "msi",
    "portable",
    "rpm",
  ]);
  assert.match(once[0].files[0].sha256, /^ba7816bf/);
  assert.deepEqual(withRelease(once, "0.10.0", dir, "2026-01-02"), once);
  assert.throws(() => withRelease(old, "0.11.0", dir, "2026-01-02"), /aucun paquet/);
  assert.throws(() => withRelease(old, "../x", dir, "2026-01-02"), /refusée/);
});

test("Windows et Linux sont publiés séparément, sans effacer l'autre", (t) => {
  const [windows, linux] = [temporary(t), temporary(t)];
  writeFileSync(join(windows, "u-fetch-0.1.0-setup.exe"), "abc");
  writeFileSync(join(linux, "u-fetch_0.1.0_amd64.deb"), "abc");
  const names = ([release]) => release.files.map(({ name }) => name);
  const one = withRelease([], "0.1.0", linux, "2026-01-02");
  assert.deepEqual(names(one), ["u-fetch_0.1.0_amd64.deb"]);
  const both = withRelease(one, "0.1.0", windows, "2026-01-02");
  assert.equal(both.length, 1);
  assert.deepEqual(names(both), ["u-fetch_0.1.0_amd64.deb", "u-fetch-0.1.0-setup.exe"]);
  // Republié : remplacé, pas doublé.
  writeFileSync(join(linux, "u-fetch_0.1.0_amd64.deb"), "abcd");
  const again = withRelease(both, "0.1.0", linux, "2026-01-03");
  assert.equal(again[0].files.length, 2);
  assert.equal(again[0].files.find(({ system }) => system === "linux").size, 4);
});

test("les versions d'essai sont à part, et seules les 7 plus récentes restent", (t) => {
  const dir = temporary(t);
  const publish = (releases, version) => {
    writeFileSync(join(dir, `u-fetch-${version}-setup.exe`), "abc");
    writeFileSync(join(dir, `u-fetch_${version}_amd64.deb`), "abc");
    return withRelease(releases, version, dir, "2026-01-02");
  };
  const stable = [{ version: "0.9.0", channel: "stable", date: "2026-01-01", files: [] }];
  let releases = stable;
  for (let day = 1; day <= 8; day++)
    releases = publish(releases, `0.9.0-nightly.2026010${day}.abcdef0`);
  assert.equal(releases[0], stable[0]);
  const nightly = releases.slice(1);
  assert.deepEqual([nightly.length, nightly[0].channel], [7, "nightly"]);
  assert.equal(nightly[0].version, "0.9.0-nightly.20260108.abcdef0");
  assert.equal(nightly.at(-1).version, "0.9.0-nightly.20260102.abcdef0");
  assert.equal(nightly[0].files.length, 2);
  // Le même jour, la dernière publiée passe devant.
  assert.equal(publish(releases, "0.9.0-nightly.20260108.0000000")[1].version.slice(-7), "0000000");
});

test("release-please change le numéro de chaque crate du dépôt", () => {
  const version = /^\[workspace\.package\]\nversion = "(.+)"/m.exec(read("Cargo.toml"))[1];
  const manifest = JSON.parse(read(".release-please-manifest.json"));
  assert.equal(manifest["."], version);
  // Une crate du dépôt n'a pas de `source` dans Cargo.lock.
  const own = read("Cargo.lock")
    .split("[[package]]")
    .filter((text) => !text.includes("\nsource = ") && text.includes(`version = "${version}"`))
    .map((text) => /name = "(.+)"/.exec(text)[1]);
  const files = JSON.parse(read("release-please-config.json")).packages["."]["extra-files"];
  const followed = files.flatMap(({ jsonpath }) => /==='(.+)'/.exec(jsonpath)?.[1] ?? []);
  assert.deepEqual(followed.toSorted(), own.toSorted());
});

test("une mise à jour du serveur qui échoue rend le binaire et la base d'avant", (t) => {
  const dir = temporary(t).replaceAll("\\", "/");
  const bin = join(dir, "bin");
  const at = (path) => join(dir, path);
  for (const folder of ["bin", "srv/u-fetch-incoming", "opt/u-fetch", "var/lib/u-fetch"])
    mkdirSync(at(folder), { recursive: true });
  // Le script, avec ses chemins sous `dir`, et des commandes du système factices. Un
  // binaire « cassé » démarre, abîme la base, puis ne répond pas.
  const script = read("deploy/update-api.sh").replaceAll(
    /(?<![\w.])\/(srv|opt|var)\//g,
    `${dir}/$1/`,
  );
  writeFileSync(at("update.sh"), script);
  const fake = (name, text) => {
    writeFileSync(join(bin, name), `#!/bin/sh\n${text}\n`);
    chmodSync(join(bin, name), 0o755);
  };
  const app = `${dir}/opt/u-fetch/u-fetch-api`;
  const base = `${dir}/var/lib/u-fetch/u-fetch.db`;
  fake("systemctl", `[ "$1" != start ] || ! grep -q casse "${app}" || echo abime > "${base}"`);
  fake("curl", `! grep -q casse "${app}"`);
  fake("sleep", "true");
  // Droits et propriétaire : sans objet ici.
  fake("install", `for last; do :; done; eval "from=\\\${$(($# - 1))}"; cp "$from" "$last"`);
  const update = (binary) => {
    writeFileSync(at("srv/u-fetch-incoming/u-fetch-api"), binary);
    const path = 'export PATH="$(cd "$1/bin" && pwd):$PATH"; sh "$1/update.sh"';
    return spawnSync("bash", ["-c", path, "bash", dir], { encoding: "utf8" });
  };
  writeFileSync(base, "donnees");

  const first = update("version 1");
  assert.equal(first.status, 0, first.stderr);
  assert.equal(readFileSync(app, "utf8"), "version 1");
  assert.ok(!existsSync(at("srv/u-fetch-incoming/u-fetch-api")));

  const second = update("casse");
  assert.equal(second.status, 1);
  assert.match(second.stderr, /version précédente rétablie/);
  assert.equal(readFileSync(app, "utf8"), "version 1");
  assert.equal(readFileSync(base, "utf8"), "donnees");
  assert.deepEqual(readdirSync(at("var/lib/u-fetch")), ["u-fetch.db"]);
});
