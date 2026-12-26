/** Actions de la coque, exécutables par raccourci ou depuis la palette (plan 07). */
export const ACTIONS = [
  "palette.open",
  "tab.new",
  "tab.close",
  "tab.close-others",
  "tab.reopen",
  "tab.pin",
  "tab.next",
  "tab.previous",
  "sidebar.toggle",
  "panel.toggle",
  "density.toggle",
  "zoom.in",
  "zoom.out",
  "zoom.reset",
  "window.new",
  "settings.open",
  "search.open",
  "split.toggle",
] as const;
export type Action = (typeof ACTIONS)[number];

/** Raccourcis par défaut, remappables par le paramètre `shortcuts` (plan 09). Format : `Ctrl+Shift+Alt+<touche>`. */
export const DEFAULT_KEYMAP: Record<Action, string | undefined> = {
  "palette.open": "Ctrl+K",
  "tab.new": "Ctrl+T",
  "tab.close": "Ctrl+W",
  "tab.close-others": undefined,
  "tab.reopen": "Ctrl+Shift+T",
  "tab.pin": undefined,
  "tab.next": "Ctrl+Tab",
  "tab.previous": "Ctrl+Shift+Tab",
  "sidebar.toggle": "Ctrl+B",
  "panel.toggle": "Ctrl+Alt+B",
  "density.toggle": undefined,
  "zoom.in": "Ctrl+=",
  "zoom.out": "Ctrl+-",
  "zoom.reset": "Ctrl+0",
  "window.new": "Ctrl+Shift+N",
  "settings.open": "Ctrl+,",
  "search.open": "Ctrl+Shift+F",
  "split.toggle": "Ctrl+Alt+L",
};

/** Raccourci remappé dans les paramètres (`shortcuts`). */
export interface KeyBinding {
  action: string;
  keys: string;
}

/** Table par défaut + remappages ; `keys` vide retire le raccourci. Actions inconnues ignorées. */
export function keymapWith(
  bindings: readonly KeyBinding[] = [],
): Record<Action, string | undefined> {
  const keymap = { ...DEFAULT_KEYMAP };
  for (const { action, keys } of bindings) {
    if ((ACTIONS as readonly string[]).includes(action))
      keymap[action as Action] = keys || undefined;
  }
  return keymap;
}

/** Raccourci d'un événement clavier, au format de la table ; `undefined` sans modificateur. */
export function shortcutOf(event: KeyboardEvent): string | undefined {
  if (!event.ctrlKey && !event.altKey) return undefined;
  let key = event.key;
  if (["Control", "Shift", "Alt", "Meta"].includes(key)) return undefined;
  // `Ctrl` `+` arrive comme `+` (avec Maj) ou `=` selon le clavier ; pavé numérique idem.
  if (key === "+" || key === "Add") key = "=";
  if (key === "Subtract") key = "-";
  if (key.length === 1) key = key.toUpperCase();
  const parts = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.shiftKey && key !== "=") parts.push("Shift");
  if (event.altKey) parts.push("Alt");
  parts.push(key);
  return parts.join("+");
}

/** Action associée à un événement clavier. */
export function actionOf(
  event: KeyboardEvent,
  keymap: Record<Action, string | undefined> = DEFAULT_KEYMAP,
): Action | undefined {
  const shortcut = shortcutOf(event);
  if (!shortcut) return undefined;
  return ACTIONS.find((action) => keymap[action] === shortcut);
}
