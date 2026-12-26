import { useEffect, useEffectEvent, type RefObject } from "react";
import { useApp } from "../context";
import { useSignal } from "../reactive";

/** Onglet de l'éditeur qui contient un champ. */
function tabOf(field: string, tabs: readonly string[]): string | undefined {
  const root = /^\w+/.exec(field)?.[0] ?? "";
  const tab =
    root === "pathParams"
      ? "params"
      : ["envelope", "action", "graphql", "messages"].includes(root)
        ? "body"
        : root;
  return tabs.includes(tab) ? tab : undefined;
}

const FIELDS =
  "input:not([type=checkbox]), textarea, select, [contenteditable=true]:not([aria-readonly=true])";

/** Champ de `within` qui contient `text`, sinon le premier. */
function fieldWith(within: Element, text: string | undefined): HTMLElement | undefined {
  const all = [...within.querySelectorAll<HTMLElement>(FIELDS)];
  const contains = (element: HTMLElement) =>
    ("value" in element ? String(element.value) : (element.textContent ?? "")).includes(text!);
  return (text && all.find(contains)) || all[0];
}

/** Mène au champ demandé par le panneau latéral : ouvre son onglet et y met le focus. */
export function useRevealField(
  itemId: string,
  tabs: readonly string[],
  openTab: (name: string) => void,
  /** Onglets de l'éditeur ; la barre d'adresse est au-dessus, dans le même écran. */
  root: RefObject<HTMLElement | null>,
) {
  const { navigation } = useApp();
  const wanted = useSignal(navigation.field);
  const reveal = useEffectEvent(() => {
    if (wanted?.itemId !== itemId) return;
    navigation.fieldShown();
    const tab = tabOf(wanted.field, tabs);
    if (tab) openTab(tab);
    const name = /\[([^\]]*)\]/.exec(wanted.field)?.[1];
    const text = wanted.text ?? (name && !/^\d+$/.test(name) ? name : undefined);
    // L'onglet se dessine d'abord ; celui qui se charge à la demande prend plus longtemps.
    let tries = 0;
    const focus = () => {
      if (!tab) {
        root.current?.closest("main")?.querySelector<HTMLElement>("[data-address]")?.focus();
        return;
      }
      const panel = root.current?.querySelector('[role="tabpanel"][data-state="active"]');
      const found = panel && fieldWith(panel, text);
      if (found) found.focus();
      else if (root.current && ++tries < 40) setTimeout(focus, 50);
    };
    setTimeout(focus);
  });
  useEffect(() => reveal(), [wanted]);
}
