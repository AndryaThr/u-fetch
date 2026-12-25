import { BUTTON, element, texts } from "./dialogs";

const HIDDEN = "u-fetch-banner-hidden";

let shown:
  | { say: (text: string) => void; gauge: (text: string, used: number, quota: number) => void }
  | undefined;

/** Part du stockage au-delà de laquelle la jauge se montre même masquée. */
const NEARLY_FULL = 0.8;

/**
 * Rappelle ce qu'un navigateur ne permet pas, et la place prise, tant qu'on ne l'a
 * pas masqué. Demande au passage que le navigateur n'efface pas les collections.
 */
export async function banner(pair: () => Promise<void>) {
  const [kept, { usage = 0, quota = 0 }] = await Promise.all([
    navigator.storage.persist(),
    navigator.storage.estimate(),
  ]);
  if (localStorage.getItem(HIDDEN) && usage < quota * NEARLY_FULL) return;
  show("web-banner-text", pair);
  const { t } = texts();
  const size = (bytes: number) =>
    new Intl.NumberFormat(document.documentElement.lang || undefined, {
      style: "unit",
      unit: bytes < 1e9 ? "megabyte" : "gigabyte",
      maximumFractionDigits: 0,
    }).format(bytes / (bytes < 1e9 ? 1e6 : 1e9));
  shown?.gauge(
    t(kept ? "web-banner-storage" : "web-banner-storage-weak", {
      used: size(usage),
      quota: size(quota),
    }),
    usage,
    quota,
  );
}

/** Un serveur a refusé cette page : dit pourquoi, même si le rappel est masqué. */
export function corsBanner(pair: () => Promise<void>) {
  if (shown) shown.say("web-banner-cors");
  else show("web-banner-cors", pair);
}

function show(text: string, pair: () => Promise<void>) {
  const { t } = texts();
  const bar = element(
    "aside",
    "fixed inset-x-0 bottom-0 z-40 flex items-center gap-2 border-t border-border bg-popover px-3 py-1 text-sm text-fg-muted",
  );
  const agent = element(
    "button",
    `${BUTTON} shrink-0 border border-border bg-bg`,
    t("web-banner-pair"),
  );
  agent.onclick = () => void pair();
  const hide = element("button", `${BUTTON} shrink-0`, t("web-banner-hide"));
  hide.onclick = () => {
    localStorage.setItem(HIDDEN, "1");
    bar.remove();
    shown = undefined;
    document.body.style.removeProperty("padding-bottom");
  };
  const words = element("p", "grow", t(text));
  words.setAttribute("role", "status");
  bar.append(words, agent, hide);
  shown = {
    say: (next) => (words.textContent = t(next)),
    gauge(label, used, quota) {
      const meter = element("meter", "w-16 shrink-0");
      meter.max = quota;
      meter.high = quota * NEARLY_FULL;
      meter.value = used;
      meter.setAttribute("aria-label", label);
      const box = element("span", "flex shrink-0 items-center gap-2");
      box.append(meter, label);
      agent.before(box);
    },
  };
  document.body.append(bar);
  document.body.style.paddingBottom = `${bar.offsetHeight}px`;
}
