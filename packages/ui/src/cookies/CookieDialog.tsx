import { useCallback, useEffect, useState } from "react";
import type { CookieDraft, CookieView } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Input, Textarea } from "../ui/field";
import { ConfirmDialog, ErrorText } from "../ui/notice";
import { DataTable } from "../ui/table";
import { useTask } from "../ui/useTask";

const EMPTY: CookieDraft = {
  name: "",
  value: "",
  domain: "",
  path: "/",
  secure: false,
  httpOnly: false,
  session: true,
  expires: null,
};

/** Cookies de la collection : ajout, suppression, import et export Netscape (plan 19). */
export function CookieDialog({ collectionId, onClose }: { collectionId: string; onClose(): void }) {
  const { i18n, transport, language } = useApp();
  const { t } = i18n;
  const { busy, error, setError, run } = useTask();
  const [cookies, setCookies] = useState<readonly CookieView[]>();
  const [filter, setFilter] = useState("");
  const [draft, setDraft] = useState(EMPTY);
  const [jar, setJar] = useState("");
  const [clearing, setClearing] = useState(false);

  const load = useCallback(
    () => transport.cookiesList(collectionId, null).then(setCookies, setError),
    [transport, collectionId, setError],
  );
  useEffect(() => void load(), [load]);
  const change = (action: () => Promise<CookieView[]>) =>
    run(async () => setCookies(await action()));

  const wanted = filter.trim().toLowerCase();
  const shown = cookies?.filter((c) => c.domain.toLowerCase().includes(wanted));

  return (
    <Dialog
      title={t("cookies-title")}
      className="top-[6vh] max-h-[86vh] w-[min(960px,94vw)] overflow-auto"
      onClose={onClose}
    >
      <div className="flex gap-2">
        <Input
          type="search"
          className="flex-1"
          aria-label={t("cookies-domain")}
          placeholder={t("cookies-domain")}
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
        <Button variant="danger" disabled={!cookies?.length} onClick={() => setClearing(true)}>
          {t("cookies-clear")}
        </Button>
      </div>
      <ErrorText error={error} />
      <div className="min-h-24 shrink-0 overflow-x-auto rounded-lg border border-border bg-bg">
        {shown?.length === 0 && <p className="p-3 text-fg-muted">{t("cookies-empty")}</p>}
        {!!shown?.length && (
          <DataTable
            columns={[
              "cookies-name",
              "cookies-value",
              "cookies-domain",
              "cookies-path",
              "cookies-flags",
              "cookies-expires",
              "cookies-actions",
            ]}
          >
            {shown.map((cookie) => (
              <tr
                key={JSON.stringify([cookie.domain, cookie.path, cookie.name])}
                className="h-row border-b border-border"
              >
                <td className="px-2">{cookie.name}</td>
                <td className="max-w-60 truncate px-2" title={cookie.value}>
                  {cookie.value}
                </td>
                <td className="px-2">{cookie.domain}</td>
                <td className="px-2">{cookie.path}</td>
                <td className="px-2 text-fg-muted">
                  {[
                    cookie.secure && t("cookies-flag-secure"),
                    cookie.httpOnly && t("cookies-flag-httponly"),
                  ]
                    .filter(Boolean)
                    .join(", ")}
                </td>
                <td className="px-2 text-fg-muted">
                  {cookie.expires
                    ? new Date(cookie.expires).toLocaleString(language)
                    : t("cookies-session")}
                </td>
                <td>
                  <Button
                    variant="ghost"
                    size="icon"
                    aria-label={`${t("cookies-delete")} ${cookie.name}`}
                    onClick={() =>
                      change(() =>
                        transport.cookieDelete(
                          collectionId,
                          cookie.domain,
                          cookie.path,
                          cookie.name,
                        ),
                      )
                    }
                  >
                    <Icon name="action.delete" />
                  </Button>
                </td>
              </tr>
            ))}
          </DataTable>
        )}
      </div>
      <form
        className="flex shrink-0 flex-col gap-2 rounded-lg border border-border bg-bg p-3"
        onSubmit={(e) => {
          e.preventDefault();
          void change(async () => {
            const next = await transport.cookieSet(collectionId, draft);
            setDraft(EMPTY);
            return next;
          });
        }}
      >
        <h3 className="font-semibold">{t("cookies-add")}</h3>
        <div className="flex flex-wrap items-center gap-2">
          {(["name", "value", "domain", "path"] as const).map((field) => (
            <Input
              key={field}
              className="min-w-32 flex-1"
              aria-label={t(`cookies-${field}`)}
              placeholder={t(`cookies-${field}`)}
              value={draft[field]}
              onChange={(e) => setDraft({ ...draft, [field]: e.target.value })}
            />
          ))}
          {(["secure", "httpOnly"] as const).map((flag) => (
            <label key={flag} className="flex items-center gap-1.5">
              <input
                type="checkbox"
                checked={draft[flag]}
                onChange={(e) => setDraft({ ...draft, [flag]: e.target.checked })}
              />
              {t(`cookies-flag-${flag.toLowerCase()}`)}
            </label>
          ))}
          <Button type="submit" disabled={busy || !draft.name || !draft.domain}>
            {t("cookies-add-action")}
          </Button>
        </div>
      </form>
      <div className="flex shrink-0 flex-col gap-2 rounded-lg border border-border bg-bg p-3">
        <h3 className="font-semibold">{t("cookies-netscape")}</h3>
        <Textarea
          rows={4}
          className="font-editor"
          aria-label={t("cookies-netscape-label")}
          value={jar}
          onChange={(e) => setJar(e.target.value)}
        />
        <div className="flex gap-2">
          <Button
            onClick={() => run(async () => setJar(await transport.cookiesExport(collectionId)))}
          >
            {t("cookies-export")}
          </Button>
          <Button
            disabled={busy || !jar.trim()}
            onClick={() => change(() => transport.cookiesImport(collectionId, jar))}
          >
            {t("cookies-import")}
          </Button>
        </div>
      </div>
      <DialogActions>
        <Button onClick={onClose}>{t("diagnostics-close")}</Button>
      </DialogActions>
      {clearing && (
        <ConfirmDialog
          title={t("cookies-clear")}
          confirm={t("cookies-clear")}
          onClose={() => setClearing(false)}
          onConfirm={() => void change(() => transport.cookiesClear(collectionId, null))}
        >
          {t("cookies-clear-confirm")}
        </ConfirmDialog>
      )}
    </Dialog>
  );
}
