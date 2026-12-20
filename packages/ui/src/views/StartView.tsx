import { For, Show } from "solid-js";
import type { AppInfo, CollectionInfo } from "../bindings";
import { CollectionsView } from "../collections/CollectionsView";
import { useApp } from "../context";
import { ACTIONS, type Action } from "../shell/keymap";

/** Onglet d'accueil : identité de l'application, collections et raccourcis clavier. */
export function StartView(props: {
  info?: AppInfo;
  keymap: Record<Action, string | undefined>;
  onOpen(collection: CollectionInfo): void;
}) {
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
      <CollectionsView onOpen={props.onOpen} />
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
