import type { ReactNode } from "react";
import { useApp } from "./context";
import { Icon, type IconName } from "./icons";
import { createSignal, useSignal, type Accessor } from "./reactive";
import { siteUrl } from "./site";
import { Button } from "./ui/button";
import { Dialog, DialogActions } from "./ui/dialog";

/**
 * Fonctions qu'un hôte peut ne pas offrir (plan 78) : la version web les montre, et
 * explique comment les obtenir quand on les ouvre.
 */
export const FEATURE_ICONS = {
  git: "git.branch",
  plugins: "app.plugins",
  capture: "app.capture",
  load: "app.load",
  grpc: "protocol.grpc",
  mcp: "protocol.mcp",
} satisfies Record<string, IconName>;
export type Feature = keyof typeof FEATURE_ICONS;

/** Limites d'un navigateur qui ne tiennent pas à un écran : seulement listées. */
const LIMITS = ["cors", "headers", "network"] as const;

export interface Features {
  has(feature: string): boolean;
  /** Lance `run`, ou explique que `feature` manque ici. */
  guard(feature: string, run: () => void): void;
  /** Explication affichée ; `all` : la liste de tout ce qui manque. */
  shown: Accessor<Feature | "all" | undefined>;
  show(what: Feature | "all" | undefined): void;
}

export function createFeatures(missing: readonly Feature[] = []): Features {
  const [shown, show] = createSignal<Feature | "all" | undefined>(undefined);
  const has = (feature: string) => !missing.includes(feature as Feature);
  return {
    has,
    shown,
    show,
    guard: (feature, run) => (has(feature) ? run() : show(feature as Feature)),
  };
}

const NAMES = Object.keys(FEATURE_ICONS) as Feature[];

/** Dialogue d'une fonction absente, ou liste de tout ce qui manque. */
export function FeatureNotice() {
  const { i18n, features, language, transport } = useApp();
  const { t } = i18n;
  const shown = useSignal(features.shown);
  if (!shown) return null;
  const close = () => features.show(undefined);
  const url = siteUrl(language, "downloads/");
  const frame = (title: string, body: ReactNode) => (
    <Dialog title={title} onClose={close}>
      {body}
      <p>
        {t("feature-download")}{" "}
        <a
          href={url}
          target="_blank"
          rel="noreferrer"
          className="text-accent underline select-text"
        >
          {url}
        </a>
      </p>
      <DialogActions>
        {shown !== "all" && (
          <Button variant="ghost" className="mr-auto" onClick={() => features.show("all")}>
            {t("feature-all")}
          </Button>
        )}
        <Button onClick={close}>{t("diagnostics-close")}</Button>
        <Button variant="primary" onClick={() => void transport.openExternal(url)}>
          <Icon name="action.export" />
          {t("feature-get")}
        </Button>
      </DialogActions>
    </Dialog>
  );
  if (shown !== "all")
    return frame(
      t(`feature-${shown}`),
      <>
        <p>{t(`feature-${shown}-text`)}</p>
        <p role="alert" className="flex items-start gap-2 rounded-md border border-danger p-3">
          <Icon name="status.error" className="mt-0.5 text-danger" />
          {t("feature-missing")}
        </p>
      </>,
    );
  return frame(
    t("feature-list-title"),
    <>
      <p className="text-fg-muted">{t("feature-list-text")}</p>
      <ul
        aria-label={t("feature-list-title")}
        tabIndex={0}
        className="flex min-h-0 flex-col gap-3 overflow-auto"
      >
        {NAMES.filter((name) => !features.has(name)).map((name) => (
          <li key={name} className="flex gap-2.5">
            <Icon name={FEATURE_ICONS[name]} className="mt-0.5 text-fg-muted" />
            <span>
              <strong className="block">{t(`feature-${name}`)}</strong>
              <span className="text-fg-muted">{t(`feature-${name}-text`)}</span>
            </span>
          </li>
        ))}
        {LIMITS.map((name) => (
          <li key={name} className="flex gap-2.5">
            <Icon name="status.error" className="mt-0.5 text-fg-muted" />
            <span>
              <strong className="block">{t(`feature-${name}`)}</strong>
              <span className="text-fg-muted">{t(`feature-${name}-text`)}</span>
            </span>
          </li>
        ))}
      </ul>
    </>,
  );
}
