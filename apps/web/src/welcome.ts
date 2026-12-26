import { siteUrl } from "@u-fetch/ui";
import { BUTTON, element, open } from "./dialogs";

const ACCEPTED = "u-fetch-welcome";
/** À augmenter quand les conditions ou la notice changent : elle se montre de nouveau. */
const VERSION = "1";

const POINTS = ["storage", "loss", "requests", "limits"] as const;
const LINKS = [
  ["web-welcome-terms", "legal/terms/"],
  ["web-welcome-privacy", "legal/privacy/"],
  ["web-welcome-help", "docs/web/"],
  ["web-limits", "docs/browser-limits/"],
  ["web-welcome-download", "downloads/"],
] as const;

/**
 * Notice à lire avant la première entrée (plan 78) : où vont les données, ce qui peut
 * les effacer, ce qui manque, et les conditions. Rien n'est écrit avant l'accord.
 */
export async function welcome(pair: () => Promise<void>): Promise<void> {
  if (localStorage.getItem(ACCEPTED) === VERSION) return;
  const { dialog, actions, closed, t, language } = open(
    "web-welcome-title",
    "web-welcome-text",
    "web-welcome-enter",
    false,
  );
  dialog.classList.add("w-[min(620px,94vw)]!");
  const list = element("ul", "flex flex-col gap-2.5");
  for (const point of POINTS) {
    const item = element("li", "flex flex-col");
    item.append(
      element("strong", "", t(`web-welcome-${point}`)),
      element("span", "text-fg-muted", t(`web-welcome-${point}-text`)),
    );
    list.append(item);
  }
  const links = element("p", "flex flex-wrap gap-x-4 gap-y-1");
  for (const [label, page] of LINKS) {
    const link = element("a", "text-accent underline", t(label));
    link.href = siteUrl(language, page);
    link.target = "_blank";
    link.rel = "noreferrer";
    links.append(link);
  }
  const agent = element("button", `${BUTTON} mr-auto`, t("web-banner-pair"));
  agent.type = "button";
  agent.onclick = () => void pair();
  actions.prepend(agent);
  actions.before(list, element("p", "", t("web-welcome-accept")), links);
  dialog.showModal();
  await closed;
  localStorage.setItem(ACCEPTED, VERSION);
}
