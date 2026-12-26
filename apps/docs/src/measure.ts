// Mesure du site (plan 80) : une page vue ajoute un à des totaux du jour. Ni cookie, ni
// stockage, ni identifiant ; rien du tout si le navigateur refuse le suivi.

const refused = () =>
  navigator.doNotTrack === "1" ||
  (navigator as { globalPrivacyControl?: boolean }).globalPrivacyControl === true;

const tell = (what: object) =>
  navigator.sendBeacon(
    "/api/view",
    JSON.stringify({ page: decodeURI(location.pathname), ...what }),
  );

export function measure() {
  // Page introuvable : son adresse n'existe pas, et peut venir de n'importe où.
  if (refused() || document.querySelector('meta[name="robots"][content="noindex"]')) return;
  const from = URL.canParse(document.referrer) ? new URL(document.referrer).hostname : "";
  tell({ referrer: from, language: navigator.language });
  addEventListener("click", ({ target }) => {
    if ((target as Element).closest?.('a[href="/app/"]')) tell({ open: true });
  });
}

/** Fait passer les téléchargements par le serveur, qui les compte, s'il répond. */
export async function countDownloads() {
  const links = [...document.querySelectorAll<HTMLAnchorElement>('a[href^="/downloads/"]')].filter(
    (link) => /^\/downloads\/[^/]+\/[^/]+$/.test(link.pathname),
  );
  if (links.length === 0 || refused()) return;
  const answer = await fetch("/api/health").catch(() => undefined);
  if (!answer?.ok) return;
  for (const link of links)
    link.setAttribute("href", `/api${link.pathname.replace("/downloads/", "/download/")}`);
}
