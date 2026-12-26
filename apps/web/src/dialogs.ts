import { createI18n, negotiate } from "@u-fetch/ui";

/** Textes dans la langue de l'interface une fois affichée, sinon celle du navigateur. */
export const texts = () => {
  const shown = document.documentElement.lang;
  const language = negotiate(shown ? [shown] : navigator.languages);
  return { language, t: createI18n(language).t };
};

interface Question {
  title: string;
  text: string;
  /** Valeurs citées par `text`. */
  args?: Record<string, string>;
  label: string;
  action: string;
  /** Message d'erreur de la réponse précédente. */
  error?: string;
  /** Réponse précédente. */
  value?: string;
  cancel?: boolean;
  /** Masque la saisie. */
  secret?: boolean;
}

export function element<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className: string,
  text = "",
): HTMLElementTagNameMap[K] {
  const made = document.createElement(tag);
  made.className = className;
  made.textContent = text;
  return made;
}

export const BUTTON = "h-control cursor-pointer rounded-md px-3";

/** Dialogue natif à compléter avant `actions`, puis à montrer (`showModal`). */
export function open(
  title: string,
  text: string,
  action: string,
  cancel: boolean,
  args?: Record<string, string>,
) {
  const { t, language } = texts();
  const dialog = element(
    "dialog",
    "pointer-events-auto m-auto w-[min(440px,90vw)] rounded-md border border-border bg-popover p-4 text-fg shadow-raised backdrop:bg-black/50",
  );
  dialog.dataset.zone = "ui";
  const form = element("form", "flex flex-col gap-3");
  const heading = element("h2", "text-lg font-semibold", t(title));
  heading.id = "web-dialog-title";
  dialog.setAttribute("aria-labelledby", heading.id);
  const actions = element("div", "flex justify-end gap-2");
  if (cancel) {
    const button = element("button", `${BUTTON} border border-border bg-bg`, t("web-cancel"));
    button.type = "button";
    button.onclick = () => dialog.close();
    actions.append(button);
  }
  const submit = element(
    "button",
    `${BUTTON} bg-primary font-semibold text-primary-foreground`,
    t(action),
  );
  actions.append(submit);
  form.append(heading, element("p", "text-fg-muted", t(text, args)), actions);
  dialog.append(form);
  document.body.append(dialog);
  // Un dialogue de l'application peut être dessous : il se fermerait au premier
  // geste fait hors de lui.
  for (const event of ["pointerdown", "focusin", "focusout"])
    dialog.addEventListener(event, (e) => e.stopPropagation());
  const escape = (event: KeyboardEvent) => {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopImmediatePropagation();
    if (cancel) dialog.close();
  };
  window.addEventListener("keydown", escape, true);
  const closed = new Promise<boolean>((resolve) => {
    let accepted = false;
    form.onsubmit = (event) => {
      event.preventDefault();
      accepted = true;
      dialog.close();
    };
    dialog.onclose = () => {
      window.removeEventListener("keydown", escape, true);
      dialog.remove();
      resolve(accepted);
    };
  });
  return { dialog, actions, closed, t, language };
}

/** Demande un texte ; `null` si l'utilisateur annule. */
export async function ask(question: Question): Promise<string | null> {
  const { title, text, action, cancel = false } = question;
  const { dialog, actions, closed, t } = open(title, text, action, cancel, question.args);
  const label = element("label", "flex flex-col gap-1", t(question.label));
  const input = element("input", "h-control rounded-md border border-border bg-bg px-2 font-mono");
  input.required = true;
  if (question.secret) input.type = "password";
  input.autocomplete = "off";
  input.spellcheck = false;
  input.value = question.value ?? "";
  label.append(input);
  actions.before(label);
  if (question.error) {
    const error = element("p", "text-danger", t(question.error, question.args));
    error.setAttribute("role", "alert");
    actions.before(error);
  }
  dialog.showModal();
  input.focus();
  return (await closed) ? input.value : null;
}

/** Affiche un message que l'utilisateur doit valider. */
export async function notice(
  title: string,
  text: string,
  action: string,
  /** Referme l'avis de lui-même : il n'a plus lieu d'être. */
  over?: Promise<unknown>,
): Promise<void> {
  const { dialog, closed } = open(title, text, action, false);
  dialog.showModal();
  await (over ? Promise.race([closed, over]) : closed);
  dialog.close();
}

/** Demande l'accord de l'utilisateur, par un geste. */
export async function confirm(
  title: string,
  text: string,
  action: string,
  args: Record<string, string>,
): Promise<boolean> {
  const { dialog, closed } = open(title, text, action, true, args);
  dialog.showModal();
  return closed;
}

/** Montre une attente jusqu'à `result` ; `null` si l'utilisateur y renonce. */
export async function waiting<T>(
  title: string,
  text: string,
  args: Record<string, string>,
  result: Promise<T>,
): Promise<T | null> {
  const { dialog, closed } = open(title, text, "web-cancel", false, args);
  dialog.showModal();
  const value = await Promise.race([result, closed.then(() => null)]);
  dialog.close();
  return value;
}

/** Propose des boutons ; rend le rang du choix, `null` si l'utilisateur annule. */
export async function choose(title: string, text: string, options: string[]) {
  const { dialog, actions, closed, t } = open(title, text, options.at(-1)!, true);
  let chosen = options.length - 1;
  for (const [i, option] of options.slice(0, -1).entries()) {
    const button = element("button", `${BUTTON} border border-border bg-bg`, t(option));
    button.onclick = () => (chosen = i);
    actions.lastElementChild!.before(button);
  }
  dialog.showModal();
  return (await closed) ? chosen : null;
}
