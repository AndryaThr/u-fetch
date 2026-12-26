import type { CoreError } from "./bindings";

const HIDDEN = "•••";

/**
 * Cache ce qui a la forme d'un secret dans un texte technique : identifiants d'une
 * adresse, jetons, et valeurs dont le nom annonce un secret. Le cœur masque déjà les
 * secrets qu'il connaît ; ceci vaut pour les messages venus d'ailleurs (git, serveurs).
 */
export function maskSecrets(text: string): string {
  return text
    .replace(/(\w+:\/\/)[^\s/@"']+@/g, `$1${HIDDEN}@`)
    .replace(/\b(Bearer|Basic|Digest|Token)\s+[\w.~+/=-]{6,}/gi, `$1 ${HIDDEN}`)
    .replace(/\beyJ[\w-]+\.[\w-]+\.[\w-]*/g, HIDDEN)
    .replace(
      /((?:^|[^\w])["']?[\w-]*(?:token|secret|passw(?:or)?d|passphrase|api[-_]?key|signature|credential)[\w-]*["']?\s*[=:]\s*)("[^"]*"|'[^']*'|[^\s&,;]+)/gi,
      `$1${HIDDEN}`,
    );
}

export interface ErrorFacts {
  code: string;
  /** Forme technique, celle des journaux : `code nom="valeur"`. */
  message: string;
  place?: string;
  cause?: string;
}

const PLACES = ["path", "file", "url", "repo", "host", "address"];
const CAUSES = ["message", "reason", "cause", "detail"];

/** Ce qu'une erreur du cœur sait, secrets masqués. */
export function errorFacts({ code, args }: CoreError): ErrorFacts {
  const entries = Object.entries(args).filter(([, value]) => value !== null && value !== "");
  const first = (names: string[]) => {
    const found = names.map((name) => args[name]).find((value) => value !== undefined);
    return found === undefined || found === null ? undefined : maskSecrets(String(found));
  };
  return {
    code,
    message: maskSecrets(
      [code, ...entries.map(([name, value]) => `${name}=${JSON.stringify(value)}`)].join(" "),
    ),
    place: first(PLACES),
    cause: first(CAUSES),
  };
}

/** Vrai si l'erreur apporte autre chose que `shown`, son message traduit. */
export const hasDetails = ({ args }: CoreError, shown: string) =>
  Object.values(args).some((value) => {
    const text = String(value ?? "").trim();
    return text !== "" && !shown.includes(text);
  });

/** Même erreur, produite par un nouvel essai. */
export const sameError = (a: CoreError, b: CoreError) =>
  a === b || (a.code === b.code && JSON.stringify(a.args) === JSON.stringify(b.args));
