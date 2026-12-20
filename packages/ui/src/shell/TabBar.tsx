import { For, Show } from "solid-js";
import { useApp } from "../context";
import { Icon, type IconName } from "../icons";
import type { Tab, Tabs } from "./tabs";

export const tabId = (key: string) => `uf-tab-${key}`;
export const panelId = (key: string) => `uf-panel-${key}`;

/**
 * Barre d'onglets (motif ARIA `tablist`, activation automatique) : flèches,
 * Début/Fin pour se déplacer, Suppr pour fermer, double-clic pour garder un
 * aperçu, clic du milieu pour fermer.
 */
export function TabBar(props: {
  tabs: Tabs;
  title(tab: Tab): string;
  icon(tab: Tab): IconName;
  onNew(): void;
}) {
  const { t } = useApp().i18n;

  const focusActive = () => {
    const key = props.tabs.active();
    if (key) document.getElementById(tabId(key))?.focus();
  };

  const onKeyDown = (e: KeyboardEvent) => {
    const list = props.tabs.tabs();
    const index = list.findIndex((tab) => tab.key === props.tabs.active());
    let target: Tab | undefined;
    switch (e.key) {
      case "ArrowRight":
        target = list[(index + 1) % list.length];
        break;
      case "ArrowLeft":
        target = list[(index - 1 + list.length) % list.length];
        break;
      case "Home":
        target = list[0];
        break;
      case "End":
        target = list[list.length - 1];
        break;
      case "Delete": {
        const key = props.tabs.active();
        if (key) props.tabs.close(key);
        e.preventDefault();
        queueMicrotask(focusActive);
        return;
      }
      default:
        return;
    }
    e.preventDefault();
    if (target) {
      props.tabs.activate(target.key);
      focusActive();
    }
  };

  return (
    <div class="uf-tabbar">
      <div class="uf-tabs" role="tablist" aria-label={t("tabs-label")} onKeyDown={onKeyDown}>
        <For each={props.tabs.tabs()}>
          {(tab) => {
            const active = () => props.tabs.active() === tab.key;
            return (
              <button
                type="button"
                role="tab"
                id={tabId(tab.key)}
                class="uf-tab"
                classList={{ "uf-tab-pinned": tab.pinned, "uf-tab-preview": tab.preview }}
                aria-selected={active()}
                aria-controls={panelId(tab.key)}
                tabIndex={active() ? 0 : -1}
                onClick={() => props.tabs.activate(tab.key)}
                onDblClick={() => props.tabs.keep(tab.key)}
                onAuxClick={(e) => e.button === 1 && props.tabs.close(tab.key)}
              >
                <Icon name={props.icon(tab)} />
                <span class="uf-tab-title">{props.title(tab)}</span>
                <Show when={tab.pinned}>
                  <Icon name="action.pin" class="uf-tab-pin" />
                  <span class="uf-sr-only">{t("tab-pinned")}</span>
                </Show>
                <Show when={tab.preview}>
                  <span class="uf-sr-only">{t("tab-preview")}</span>
                </Show>
                {/* Fermeture à la souris ; au clavier : Suppr ou Ctrl+W. */}
                <span
                  class="uf-tab-close"
                  aria-hidden="true"
                  onClick={(e) => {
                    e.stopPropagation();
                    props.tabs.close(tab.key);
                  }}
                >
                  <Icon name="action.close" />
                </span>
              </button>
            );
          }}
        </For>
      </div>
      <button
        type="button"
        class="uf-icon-button"
        aria-label={t("action-tab-new")}
        title={t("action-tab-new")}
        onClick={() => props.onNew()}
      >
        <Icon name="action.new" />
      </button>
    </div>
  );
}
