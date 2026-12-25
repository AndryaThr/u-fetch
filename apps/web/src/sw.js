// Service worker : toute l'application en cache, servie hors ligne, avec les
// en-têtes de sécurité qu'un simple hébergeur de fichiers n'envoie pas.
// `vite.config.ts` remplit les trois constantes à la construction.
const VERSION = "__VERSION__";
const FILES = __FILES__;
const HEADERS = __HEADERS__;
/** Dossier de l'application : `/`, ou `/app/` sur le site public. */
const BASE = new URL(".", self.location.href).pathname;

self.addEventListener("install", (event) => {
  event.waitUntil(caches.open(VERSION).then((cache) => cache.addAll(FILES)));
});

// Une nouvelle version attend que les pages de l'ancienne soient fermées.
self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((names) => names.filter((name) => name !== VERSION))
      .then((old) => Promise.all(old.map((name) => caches.delete(name))))
      .then(() => self.clients.claim()),
  );
});

async function cached(request, path) {
  const cache = await caches.open(VERSION);
  const response = (await cache.match(path)) ?? (await fetch(request));
  if (!response.ok) return response;
  const headers = new Headers(response.headers);
  for (const [name, value] of Object.entries(HEADERS)) headers.set(name, value);
  // Contenus à scripts : isolés de l'application par une origine opaque.
  if (path === "frame.html") headers.set("Content-Security-Policy", "sandbox allow-scripts");
  return new Response(response.body, {
    status: response.status,
    statusText: response.statusText,
    headers,
  });
}

self.addEventListener("fetch", (event) => {
  const { request } = event;
  const { origin, pathname } = new URL(request.url);
  const path = pathname.startsWith(BASE) ? pathname.slice(BASE.length) || "./" : undefined;
  // Les API, y compris le relais de cette origine, ne passent jamais par le cache.
  if (origin !== self.location.origin || request.method !== "GET") return;
  if (FILES.includes(path)) event.respondWith(cached(request, path));
});
