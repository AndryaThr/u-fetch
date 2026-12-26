import { siteUrl } from "@u-fetch/ui";
import { BUTTON, element, texts } from "./dialogs";

/** Part du stockage au-delà de laquelle la page prévient. */
const NEARLY_FULL = 0.8;

let shown: HTMLElement | undefined;

/** Demande que le navigateur garde les collections, et prévient quand la place manque. */
export async function storageBanner() {
  const [, { usage = 0, quota = 0 }] = await Promise.all([
    navigator.storage.persist(),
    navigator.storage.estimate(),
  ]);
  if (usage < quota * NEARLY_FULL) return;
  const size = (bytes: number) =>
    new Intl.NumberFormat(document.documentElement.lang || undefined, {
      style: "unit",
      unit: bytes < 1e9 ? "megabyte" : "gigabyte",
      maximumFractionDigits: 0,
    }).format(bytes / (bytes < 1e9 ? 1e6 : 1e9));
  show(texts().t("web-banner-storage", { used: size(usage), quota: size(quota) }));
}

/** Un serveur a refusé cette page : dit pourquoi, et montre les façons de s'en passer. */
export const corsBanner = (pair: () => Promise<void>) => show(texts().t("web-banner-cors"), pair);

/** Bandeau sous l'application, qui lui laisse la place (`body` dans `tailwind.css`). */
function show(text: string, pair?: () => Promise<void>) {
  const { t, language } = texts();
  shown?.remove();
  const bar = element(
    "aside",
    "flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border-t border-border bg-popover px-3 py-1 text-sm text-fg-muted",
  );
  const words = element("p", "min-w-[16rem] flex-1", text);
  words.setAttribute("role", "status");
  bar.append(words);
  if (pair) {
    for (const [label, page] of [
      ["web-limits", "docs/browser-limits/"],
      ["web-welcome-download", "downloads/"],
    ] as const) {
      const link = element("a", "shrink-0 text-accent underline", t(label));
      link.href = siteUrl(language, page);
      link.target = "_blank";
      link.rel = "noreferrer";
      bar.append(link);
    }
    const agent = element(
      "button",
      `${BUTTON} shrink-0 border border-border bg-bg`,
      t("web-banner-pair"),
    );
    agent.onclick = () => void pair();
    bar.append(agent);
  }
  const hide = element("button", `${BUTTON} shrink-0`, t("web-banner-hide"));
  hide.onclick = () => bar.remove();
  bar.append(hide);
  shown = bar;
  document.body.append(bar);
}
