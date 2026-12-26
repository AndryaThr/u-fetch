import { useEffect, useEffectEvent, useState } from "react";
import type { CoreError, PagePreview } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { ErrorText } from "../ui/notice";
import { ScriptFrame } from "./ScriptFrame";

/** L'aperçu ne joint aucun hôte : une réponse ne sort pas de l'application. */
const HEAD = `<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:">`;

/** Ce qu'une page peut demander : sans rien de tel, il n'y a rien à charger. */
const RESOURCES = /<(img|link|source|video|input|image|picture)\b|url\(|@import/i;

/**
 * Aperçu d'une page (plan 79). Ses images, styles et polices ne se chargent que sur
 * demande, ou pour les sites choisis dans les paramètres ; le cœur les demande et les
 * écrit dans la page.
 */
export function PageView({
  html,
  url,
  page,
  load,
}: {
  html: string;
  /** Adresse finale d'une page web ; absente pour un autre contenu. */
  url?: string;
  page?: PagePreview;
  load(asked: boolean): Promise<void>;
}) {
  const { i18n, settings, transport } = useApp();
  const { t } = i18n;
  const [error, setError] = useState<CoreError>();
  const scripts = settings.get<boolean>("response.htmlPreviewScripts") ?? false;
  const loadable = url !== undefined && RESOURCES.test(html);
  const [loading, setLoading] = useState(loadable && !page);
  const scripted = url !== undefined && !scripts && /<script\b/i.test(html);

  const ask = (asked: boolean) =>
    load(asked)
      .then(undefined, setError)
      .then(() => setLoading(false));
  const start = () => {
    setLoading(true);
    setError(undefined);
    void ask(true);
  };
  const opened = useEffectEvent(() => {
    if (loading) void ask(false);
  });
  useEffect(() => opened(), []);

  const host = url && URL.canParse(url) ? new URL(url).hostname : "";
  const always = () => {
    const sites = settings.get<string[]>("response.previewSites") ?? [];
    settings.set("response.previewSites", [...sites, host]).catch(setError);
    start();
  };
  const failed = page?.resources.filter((resource) => resource.error) ?? [];
  const status = loading
    ? t("preview-loading")
    : page
      ? [
          t("preview-loaded", { count: page.resources.length - failed.length }),
          failed.length > 0 && t("preview-failed", { count: failed.length }),
          page.skipped > 0 && t("preview-skipped", { count: page.skipped }),
        ]
          .filter(Boolean)
          .join(" ")
      : t("preview-not-loaded");
  const document = HEAD + (page?.html ?? html);
  const title = t("viewer-tab-preview");
  return (
    <div className="flex h-full flex-col">
      {(loadable || scripted) && (
        <div className="flex flex-col gap-1 border-b border-border px-3 py-1.5">
          {loadable && (
            <div className="flex flex-wrap items-center gap-2">
              <p role="status">{status}</p>
              {!page && !loading && (
                <>
                  <Button onClick={start}>{t("preview-load")}</Button>
                  {host && (
                    <Button variant="ghost" onClick={always}>
                      {t("preview-always", { host })}
                    </Button>
                  )}
                </>
              )}
            </div>
          )}
          {failed.some((resource) => resource.error?.code === "browser-blocked") && (
            <p className="text-fg-muted">{t("preview-cors")}</p>
          )}
          {scripted && (
            <div className="flex flex-wrap items-center gap-2">
              <p className="text-fg-muted">{t("preview-scripts")}</p>
              <Button
                variant="ghost"
                onClick={() => transport.openExternal(url).catch((reason) => setError(reason))}
              >
                {t("preview-open")}
              </Button>
            </div>
          )}
          <ErrorText error={error} />
        </div>
      )}
      {scripts ? (
        <ScriptFrame html={document} title={title} className="min-h-0 w-full flex-1 bg-white" />
      ) : (
        // `sandbox` vide : ni script, ni formulaire, ni accès à l'application.
        <iframe
          sandbox=""
          title={title}
          srcDoc={document}
          className="min-h-0 w-full flex-1 bg-white"
        />
      )}
    </div>
  );
}
