import { createI18n, negotiate } from "@u-fetch/ui";

/** Langue de l'interface une fois affichée, sinon celle du navigateur. */
const texts = () => {
  const shown = document.documentElement.lang;
  return createI18n(negotiate(shown ? [shown] : navigator.languages));
};

interface Question {
  title: string;
  text: string;
  label: string;
  action: string;
  /** Message d'erreur de la réponse précédente. */
  error?: string;
  /** Réponse précédente. */
  value?: string;
  cancel?: boolean;
}

function element<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className: string,
  text = "",
): HTMLElementTagNameMap[K] {
  const made = document.createElement(tag);
  made.className = className;
  made.textContent = text;
  return made;
}

const BUTTON = "h-control cursor-pointer rounded-md px-3";

function open(title: string, text: string, action: string, cancel: boolean) {
  const { t } = texts();
  const dialog = element(
    "dialog",
    "m-auto w-[min(440px,90vw)] rounded-md border border-border bg-popover p-4 text-fg shadow-raised backdrop:bg-black/50",
  );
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
  form.append(heading, element("p", "text-fg-muted", t(text)), actions);
  dialog.append(form);
  document.body.append(dialog);
  const closed = new Promise<boolean>((resolve) => {
    let accepted = false;
    form.onsubmit = (event) => {
      event.preventDefault();
      accepted = true;
      dialog.close();
    };
    dialog.oncancel = (event) => {
      if (!cancel) event.preventDefault();
    };
    dialog.onclose = () => {
      dialog.remove();
      resolve(accepted);
    };
  });
  return { dialog, actions, closed, t };
}

/** Demande un texte ; `null` si l'utilisateur annule. */
export async function ask(question: Question): Promise<string | null> {
  const { title, text, action, cancel = false } = question;
  const { dialog, actions, closed, t } = open(title, text, action, cancel);
  const label = element("label", "flex flex-col gap-1", t(question.label));
  const input = element("input", "h-control rounded-md border border-border bg-bg px-2 font-mono");
  input.required = true;
  input.autocomplete = "off";
  input.spellcheck = false;
  input.value = question.value ?? "";
  label.append(input);
  actions.before(label);
  if (question.error) {
    const error = element("p", "text-danger", t(question.error));
    error.setAttribute("role", "alert");
    actions.before(error);
  }
  dialog.showModal();
  input.focus();
  return (await closed) ? input.value : null;
}

/** Affiche un message que l'utilisateur doit valider. */
export async function notice(title: string, text: string, action: string): Promise<void> {
  const { dialog, closed } = open(title, text, action, false);
  dialog.showModal();
  await closed;
}
