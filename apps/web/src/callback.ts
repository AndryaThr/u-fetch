/** Canal par lequel la page de retour OAuth parle à l'application. */
export const SIGNED_IN = "u-fetch-signed-in";

/** Rend le retour du fournisseur (requête ou fragment), puis l'efface de l'adresse. */
export function handBack() {
  const answer = location.search.slice(1) || location.hash.slice(1);
  history.replaceState(null, "", location.pathname);
  new BroadcastChannel(SIGNED_IN).postMessage(answer);
}
