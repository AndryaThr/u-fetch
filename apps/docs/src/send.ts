// Envoi du formulaire de feedback du site, chargé sur sa seule page.
import { browserName } from "@u-fetch/ui/browser";
import RULES from "./secret-rules.json";

/** Bits à zéro demandés par le serveur (`uf_model::feedback::PROOF_BITS`). */
const PROOF_BITS = 16;
const DRAFT = "u-fetch-feedback";
const TEXTS = ["title", "message", "steps", "expected", "actual"];

/** Résout le petit calcul du serveur, par lots pour ne pas figer la page. */
export async function solve(challenge: string): Promise<number> {
  const encoder = new TextEncoder();
  for (let start = 0; ; start += 512) {
    const digests = await Promise.all(
      Array.from({ length: 512 }, (_, i) =>
        crypto.subtle.digest("SHA-256", encoder.encode(`${challenge}.${start + i}`)),
      ),
    );
    const found = digests.findIndex(
      (digest) => new DataView(digest).getUint32(0) >>> (32 - PROOF_BITS) === 0,
    );
    if (found >= 0) return start + found;
  }
}

/** Champs dont le texte ressemble à un secret. */
export const secretFields = (values: Record<string, unknown>) =>
  TEXTS.filter((name) =>
    RULES.some(({ pattern, flags }) => new RegExp(pattern, flags).test(String(values[name] ?? ""))),
  );

/** Refus du serveur, ou serveur absent. */
class Refused extends Error {
  constructor(
    code: string,
    readonly minutes = 0,
  ) {
    super(code);
  }
}

async function call<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(path, init).catch(() => undefined);
  const body = (await response?.json().catch(() => undefined)) as
    (T & { error?: string; retryAfter?: number }) | undefined;
  if (response?.ok && body) return body;
  if (!body?.error || (response && response.status >= 500)) throw new Refused("unreachable");
  throw body.error === "too-many"
    ? new Refused("wait", Math.ceil((body.retryAfter ?? 60) / 60))
    : new Refused(body.error);
}

export function feedbackForm(form: HTMLFormElement) {
  const start = performance.now();
  const part = <E extends HTMLElement>(selector: string) =>
    document.querySelector<E>(`#feedback${selector}`)!;
  const technical = {
    version: "",
    system: browserName(),
    language: document.documentElement.lang,
  };
  for (const place of form.querySelectorAll<HTMLElement>("[data-technical]"))
    place.textContent = technical[place.dataset.technical as keyof typeof technical];

  // Brouillon gardé dans cet onglet seulement, jusqu'à l'envoi.
  const values = () => Object.fromEntries(new FormData(form)) as Record<string, string>;
  const kept = JSON.parse(sessionStorage.getItem(DRAFT) ?? "{}") as Record<string, string>;
  for (const [name, value] of Object.entries(kept)) {
    const field = form.elements.namedItem(name);
    if (field instanceof HTMLInputElement && field.type === "checkbox") continue;
    if (field && "value" in field) (field as { value: string }).value = value;
  }
  form.addEventListener("input", () => {
    sessionStorage.setItem(DRAFT, JSON.stringify(values()));
    part("-secret").hidden = true;
  });

  const say = (error?: Refused) => {
    const place = part("-error");
    place.hidden = !error;
    if (!error) return;
    const template = (code: string) =>
      form.querySelector<HTMLTemplateElement>(`template[data-error="${code}"]`);
    const text = (template(error.message) ?? template("refused"))!.content.textContent!;
    place.textContent = text
      .replace("{minutes}", String(error.minutes))
      .replace("{reason}", error.message);
  };

  const submit = form.querySelector<HTMLButtonElement>("[type=submit]")!;
  const send = async (accepted: boolean) => {
    const { kind, title, message, email, website, ...rest } = values();
    const bug = kind === "bug";
    const detail = (name: string) => (bug ? rest[name] : "") ?? "";
    const draft = {
      kind,
      title: title!,
      message: message!,
      steps: detail("steps"),
      expected: detail("expected"),
      actual: detail("actual"),
      email,
      technical: rest.technical ? technical : null,
    };
    const secrets = accepted ? [] : secretFields(draft);
    part("-secret").hidden = secrets.length === 0;
    if (secrets.length > 0) {
      part("-secret [data-fields]").textContent = `(${secrets
        .map((name) => form.querySelector(`label[for="feedback-${name}"]`)!.textContent)
        .join(", ")})`;
      return;
    }
    say();
    submit.disabled = true;
    try {
      const { challenge } = await call<{ challenge: string }>("/api/feedback/challenge");
      const answer = await solve(challenge);
      const { ticket } = await call<{ ticket: string }>("/api/feedback", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          ...draft,
          website,
          source: "site",
          challenge,
          answer,
          elapsed: Math.round(performance.now() - start),
        }),
      });
      sessionStorage.removeItem(DRAFT);
      form.hidden = true;
      const sent = part("-sent");
      sent.querySelector("[data-ticket]")!.textContent = ticket;
      sent.hidden = false;
      sent.focus();
    } catch (error) {
      say(error instanceof Refused ? error : new Refused("unreachable"));
    } finally {
      submit.disabled = false;
    }
  };
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    void send(false);
  });
  part("-secret button").addEventListener("click", () => void send(true));
}
