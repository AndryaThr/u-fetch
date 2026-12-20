import { createSignal, For, onMount, Show } from "solid-js";
import type { CookieDraft, CookieView, CoreError } from "../bindings";
import { useApp } from "../context";
import { applyCookiePatch, type CookieDraftPatch } from "./model";
import { Dialog } from "../shell/Dialog";

const emptyDraft = (): CookieDraft => ({
  name: "",
  value: "",
  domain: "",
  path: "/",
  secure: false,
  httpOnly: false,
  session: true,
  expires: null,
});

/** Gestionnaire de cookies de la collection (plan 19) : ajout, suppression, import/export Netscape. */
export function CookieDialog(props: { collectionId: string; onClose(): void }) {
  const { i18n, transport } = useApp();
  const { t, error } = i18n;
  const [cookies, setCookies] = createSignal<CookieView[]>([]);
  const [draft, setDraft] = createSignal<CookieDraft>(emptyDraft());
  const [domainFilter, setDomainFilter] = createSignal("");
  const [netText, setNetText] = createSignal("");
  const [failure, setFailure] = createSignal<CoreError>();
  const [busy, setBusy] = createSignal(false);

  const run = (action: () => Promise<CookieView[]>) => {
    setBusy(true);
    setFailure(undefined);
    action()
      .then(setCookies)
      .catch((reason: CoreError) => setFailure(reason))
      .finally(() => setBusy(false));
  };
  const load = () =>
    run(() => transport.cookiesList(props.collectionId, domainFilter().trim() || null));
  onMount(load);
  const patch = (change: CookieDraftPatch) => setDraft((old) => applyCookiePatch(old, change));
  const add = () => run(() => transport.cookieSet(props.collectionId, draft()));
  const remove = (cookie: CookieView) =>
    run(() => transport.cookieDelete(props.collectionId, cookie.domain, cookie.path, cookie.name));
  const clear = () => {
    if (!window.confirm(t("cookies-clear-confirm"))) return;
    run(() => transport.cookiesClear(props.collectionId, null));
  };
  const exportJar = () => {
    setFailure(undefined);
    transport
      .cookiesExport(props.collectionId)
      .then(setNetText)
      .catch((reason: CoreError) => setFailure(reason));
  };
  const importJar = () => run(() => transport.cookiesImport(props.collectionId, netText()));
  const expiry = (cookie: CookieView) =>
    cookie.expires ? new Date(cookie.expires).toLocaleString() : t("cookies-session");

  return (
    <Dialog title={t("cookies-title")} onClose={props.onClose} busy={busy()} class="uf-dialog-wide">
      <div class="uf-cookie-filters">
        <label class="uf-request-field">
          <span>{t("cookies-domain")}</span>
          <input
            type="text"
            value={domainFilter()}
            onInput={(event) => setDomainFilter(event.currentTarget.value)}
          />
        </label>
        <button type="button" onClick={load}>
          {t("cookies-refresh")}
        </button>
        <button type="button" class="uf-link" onClick={clear}>
          {t("cookies-clear")}
        </button>
      </div>
      <Show when={failure()}>
        {(reason) => (
          <p class="uf-error" role="alert">
            {error(reason())}
          </p>
        )}
      </Show>
      <Show
        when={cookies().length === 0}
        fallback={
          <table class="uf-cookie-table">
            <thead>
              <tr>
                <th scope="col">{t("cookies-name")}</th>
                <th scope="col">{t("cookies-value")}</th>
                <th scope="col">{t("cookies-domain")}</th>
                <th scope="col">{t("cookies-path")}</th>
                <th scope="col">{t("cookies-flags")}</th>
                <th scope="col">{t("cookies-expires")}</th>
                <th scope="col">
                  <span class="uf-visually-hidden">{t("cookies-actions")}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              <For each={cookies()}>
                {(cookie) => (
                  <tr>
                    <td>{cookie.name}</td>
                    <td>{cookie.value}</td>
                    <td>{cookie.domain}</td>
                    <td>{cookie.path}</td>
                    <td>
                      {[
                        cookie.secure ? t("cookies-flag-secure") : "",
                        cookie.httpOnly ? t("cookies-flag-httponly") : "",
                      ]
                        .filter(Boolean)
                        .join(" ")}
                    </td>
                    <td>{expiry(cookie)}</td>
                    <td>
                      <button type="button" class="uf-link" onClick={() => remove(cookie)}>
                        {t("cookies-delete")}
                      </button>
                    </td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        }
      >
        <p class="uf-muted">{t("cookies-empty")}</p>
      </Show>
      <h3>{t("cookies-add")}</h3>
      <div class="uf-cookie-add">
        <label class="uf-request-field">
          <span>{t("cookies-name")}</span>
          <input
            type="text"
            value={draft().name}
            onInput={(event) => patch({ name: event.currentTarget.value })}
          />
        </label>
        <label class="uf-request-field">
          <span>{t("cookies-value")}</span>
          <input
            type="text"
            value={draft().value}
            onInput={(event) => patch({ value: event.currentTarget.value })}
          />
        </label>
        <label class="uf-request-field">
          <span>{t("cookies-domain")}</span>
          <input
            type="text"
            value={draft().domain}
            onInput={(event) => patch({ domain: event.currentTarget.value })}
          />
        </label>
        <label class="uf-request-field">
          <span>{t("cookies-path")}</span>
          <input
            type="text"
            value={draft().path}
            onInput={(event) => patch({ path: event.currentTarget.value })}
          />
        </label>
        <label class="uf-check">
          <input
            type="checkbox"
            checked={draft().secure}
            onChange={(event) => patch({ secure: event.currentTarget.checked })}
          />
          <span>{t("cookies-flag-secure")}</span>
        </label>
        <label class="uf-check">
          <input
            type="checkbox"
            checked={draft().httpOnly}
            onChange={(event) => patch({ httpOnly: event.currentTarget.checked })}
          />
          <span>{t("cookies-flag-httponly")}</span>
        </label>
        <button type="button" class="uf-primary" onClick={add}>
          {t("cookies-add-action")}
        </button>
      </div>
      <h3>{t("cookies-netscape")}</h3>
      <div class="uf-cookie-netscape">
        <label class="uf-request-field">
          <span>{t("cookies-netscape-label")}</span>
          <textarea
            rows="5"
            value={netText()}
            onInput={(event) => setNetText(event.currentTarget.value)}
          />
        </label>
        <button type="button" onClick={exportJar}>
          {t("cookies-export")}
        </button>
        <button type="button" onClick={importJar}>
          {t("cookies-import")}
        </button>
      </div>
      <div class="uf-dialog-actions">
        <button type="button" onClick={props.onClose}>
          {t("collection-cancel")}
        </button>
      </div>
    </Dialog>
  );
}
