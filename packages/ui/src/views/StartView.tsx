import { For, Show } from "solid-js";
import type { AppInfo } from "../bindings";
import { useApp } from "../context";
import { ACTIONS, type Action } from "../shell/keymap";

/** Onglet d'accueil : identité de l'application et raccourcis clavier. */
export function StartView(props: { info?: AppInfo; keymap: Record<Action, string | undefined> }) {
  const { t } = useApp().i18n;
  const bound = () => ACTIONS.filter((action) => props.keymap[action]);
  return (
    <div class="uf-view">
      <Show when={props.info}>
        {(info) => (
          <h1>
            {info().name} <small>{t("app-version", { version: info().version })}</small>
          </h1>
        )}
      </Show>
      <p class="uf-muted">{t("app-tagline")}</p>
      <h2>{t("start-shortcuts")}</h2>
      <dl class="uf-shortcuts">
        <For each={bound()}>
          {(action) => (
            <>
              <dt>{t(`action-${action.replace(".", "-")}`)}</dt>
              <dd>
                <kbd>{props.keymap[action]}</kbd>
              </dd>
            </>
          )}
        </For>
      </dl>
    </div>
  );
}
