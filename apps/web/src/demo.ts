import type { Transport } from "@u-fetch/ui";

/**
 * Collections d'`examples/demo` (plan 78), pour le développement seulement : elles
 * appellent le serveur de test que lance `yarn demo`. `serveur/` ne sert qu'au bureau.
 */
const FILES = import.meta.glob<string>(
  ["../../../examples/demo/**", "!../../../examples/demo/*/serveur/**"],
  { query: "?url", import: "default", eager: true },
);

/** Posées une fois : effacer une collection reste possible. */
const SEEDED = "u-fetch-demo";

/** Écrit les fichiers avant le démarrage du cœur ; rend les dossiers à ajouter ensuite. */
async function write(): Promise<string[]> {
  const root = await navigator.storage.getDirectory();
  const home = await root.getDirectoryHandle("collections", { create: true });
  const names = new Set<string>();
  await Promise.all(
    Object.entries(FILES).map(async ([source, url]) => {
      const steps = source.split("/examples/demo/")[1]!.split("/");
      names.add(steps[0]!);
      const name = steps.pop()!;
      let folder = home;
      for (const step of steps) folder = await folder.getDirectoryHandle(step, { create: true });
      const file = await (await folder.getFileHandle(name, { create: true })).createWritable();
      const response = await fetch(url);
      if (!response.ok) throw new Error(`${source} : ${response.status}`);
      await file.write(await response.blob());
      await file.close();
    }),
  );
  return [...names].sort();
}

/** À appeler avant le cœur ; la fonction rendue s'appelle quand il répond. */
export async function demo(): Promise<(transport: Transport) => Promise<void>> {
  if (localStorage.getItem(SEEDED)) return async () => {};
  const names = await write();
  return async (transport) => {
    for (const name of names) {
      const { collection } = await transport.collectionAdd(`/collections/${name}`);
      await transport.collectionTrust(collection.id, true);
    }
    localStorage.setItem(SEEDED, "1");
  };
}
