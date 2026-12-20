import { createResource, For, Show } from "solid-js";
import { createI18n, LANGUAGES, negotiate, type Language } from "./i18n";
import type { Transport } from "./transport";

export function App(props: { transport: Transport }) {
  const i18n = createI18n(negotiate(navigator.languages));
  const { t } = i18n;
  const [info] = createResource(async () => {
    const info = await props.transport.appInfo();
    i18n.setLanguage(negotiate([info.systemLanguage]));
    requestAnimationFrame(() => void props.transport.uiReady());
    return info;
  });

  return (
    <main class="app" lang={i18n.language()}>
      <Show when={info()}>
        {(info) => (
          <h1>
            {info().name} <small>{t("app-version", { version: info().version })}</small>
          </h1>
        )}
      </Show>
      <label>
        {t("language-label")}{" "}
        <select
          value={i18n.language()}
          onChange={(e) => i18n.setLanguage(e.currentTarget.value as Language)}
        >
          <For each={LANGUAGES}>
            {(lang) => <option value={lang}>{t(`language-${lang}`)}</option>}
          </For>
        </select>
      </label>
    </main>
  );
}
