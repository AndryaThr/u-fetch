import type { EntryKind } from "./bindings";
import { useApp } from "./context";
import { Icon, type IconName } from "./icons";
import { siteUrl } from "./site";
import { Button } from "./ui/button";
import { Dialog, DialogActions } from "./ui/dialog";
import { Empty } from "./ui/empty";
import { Pane } from "./ui/pane";

/** Vrai dans la version web réduite (plan 83) : l'essentiel, le reste est au bureau. */
export const useEssential = () => useApp().transport.essential === true;

/** Éléments que la version web réduite ouvre. */
const KINDS: readonly EntryKind[] = ["folder", "request", "example"];
export const isEssential = (kind: EntryKind) => KINDS.includes(kind);

/** Ce que l'application de bureau a en plus, puis ce qu'un navigateur empêche. */
const MORE = {
  automation: "app.automation",
  scripts: "action.code",
  realtime: "protocol.ws",
  protocols: "protocol.grpc",
  auth: "env.protected",
  git: "git.branch",
  load: "app.load",
  capture: "app.capture",
  plugins: "app.plugins",
  matrix: "action.matrix",
  settings: "app.settings",
  cors: "status.info",
  headers: "status.info",
  network: "status.info",
} satisfies Record<string, IconName>;

function useDownload() {
  const { transport, language } = useApp();
  const url = siteUrl(language, "downloads/");
  return { url, open: () => void transport.openExternal(url) };
}

/** Seule entrée qui parle des fonctions du bureau : leur liste et le téléchargement. */
export function MoreDialog({ onClose }: { onClose(): void }) {
  const { t } = useApp().i18n;
  const { url, open } = useDownload();
  return (
    <Dialog title={t("more-title")} onClose={onClose}>
      <p className="text-fg-muted">{t("more-text")}</p>
      <ul
        aria-label={t("more-title")}
        tabIndex={0}
        className="flex min-h-0 flex-col gap-3 overflow-auto"
      >
        {Object.entries(MORE).map(([name, icon]) => (
          <li key={name} className="flex gap-2.5">
            <Icon name={icon} className="mt-0.5 text-fg-muted" />
            <span>
              <strong className="block">{t(`more-${name}`)}</strong>
              <span className="text-fg-muted">{t(`more-${name}-text`)}</span>
            </span>
          </li>
        ))}
      </ul>
      <p>
        {t("more-download")}{" "}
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
        <Button onClick={onClose}>{t("diagnostics-close")}</Button>
        <Button variant="primary" onClick={open}>
          <Icon name="action.export" />
          {t("more-get")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

/** À la place d'un élément que cette version n'ouvre pas. */
export function DesktopOnly() {
  const { t } = useApp().i18n;
  const { open } = useDownload();
  return (
    <Pane className="flex-1">
      <Empty illustration="welcome" text={t("desktop-only-item")}>
        <Button variant="primary" onClick={open}>
          <Icon name="action.export" />
          {t("more-get")}
        </Button>
      </Empty>
    </Pane>
  );
}
