import { useState } from "react";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import {
  ACTIONS,
  DEFAULT_KEYMAP,
  keymapWith,
  shortcutOf,
  type Action,
  type KeyBinding,
} from "../shell/keymap";
import { Button } from "../ui/button";
import { Input } from "../ui/field";
import { ErrorText } from "../ui/notice";

/** Toutes les actions et leur raccourci : on le change en appuyant sur les touches. */
export function ShortcutsSetting() {
  const { i18n, settings } = useApp();
  const { t } = i18n;
  const bindings = settings.get<KeyBinding[]>("shortcuts") ?? [];
  const keymap = keymapWith(bindings);
  const [query, setQuery] = useState("");
  const [recording, setRecording] = useState<Action>();
  const [conflict, setConflict] = useState<{ action: Action; keys: string; other: Action }>();
  const [error, setError] = useState<CoreError>();

  const label = (action: Action) => t(`action-${action.replace(".", "-")}`);
  const wanted = query.trim().toLowerCase();
  const shown = ACTIONS.filter((action) =>
    `${label(action)} ${keymap[action] ?? ""}`.toLowerCase().includes(wanted),
  );

  /** `undefined` : retour au raccourci d'origine. */
  const save = (changes: Partial<Record<Action, string | undefined>>) => {
    setRecording(undefined);
    setConflict(undefined);
    const next = [
      ...bindings.filter(({ action }) => !(action in changes)),
      ...Object.entries(changes).flatMap(([action, keys]) =>
        keys === undefined || keys === (DEFAULT_KEYMAP[action as Action] ?? "")
          ? []
          : [{ action, keys }],
      ),
    ];
    settings.set("shortcuts", next).then(() => setError(undefined), setError);
  };
  /** Prend `keys`, ou signale l'action qui les a déjà. */
  const take = (action: Action, keys: string | undefined) => {
    const other = keys && ACTIONS.find((item) => item !== action && keymap[item] === keys);
    setRecording(undefined);
    if (keys && other) setConflict({ action, keys, other });
    else save({ [action]: keys });
  };

  return (
    <div className="flex w-full flex-col gap-2">
      <Input
        type="search"
        className="w-72 max-w-full"
        aria-label={t("shortcuts-search")}
        placeholder={t("shortcuts-search")}
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
      <ErrorText error={error} />
      {shown.length === 0 && <p className="text-fg-muted">{t("settings-empty")}</p>}
      <ul className="divide-y divide-border rounded-md border border-border empty:hidden">
        {shown.map((action) => {
          const initial = DEFAULT_KEYMAP[action];
          const changed = keymap[action] !== initial;
          return (
            <li key={action} className="px-3 py-1">
              <div className="flex min-h-control flex-wrap items-center gap-2">
                <span className="min-w-40 flex-1">{label(action)}</span>
                {changed && (
                  <Button
                    variant="ghost"
                    aria-label={t("shortcuts-reset", { action: label(action) })}
                    title={initial ?? t("shortcuts-none")}
                    onClick={() => take(action, initial)}
                  >
                    {t("settings-reset")}
                  </Button>
                )}
                {keymap[action] && (
                  <Button
                    variant="ghost"
                    size="icon"
                    aria-label={t("shortcuts-remove", { action: label(action) })}
                    title={t("shortcuts-remove", { action: label(action) })}
                    onClick={() => save({ [action]: "" })}
                  >
                    <Icon name="action.close" />
                  </Button>
                )}
                <Button
                  className="min-w-40 justify-center"
                  aria-label={t("shortcuts-change", {
                    action: label(action),
                    keys: keymap[action] ?? t("shortcuts-none"),
                  })}
                  aria-pressed={recording === action}
                  onClick={() => {
                    setConflict(undefined);
                    setRecording(recording === action ? undefined : action);
                  }}
                  onBlur={() => setRecording(undefined)}
                  onKeyDown={(e) => {
                    if (recording !== action || e.key === "Tab") return;
                    // Ni l'application ni le bouton ne doivent agir sur ces touches.
                    e.preventDefault();
                    e.stopPropagation();
                    if (e.key === "Escape") return setRecording(undefined);
                    const keys = shortcutOf(e.nativeEvent);
                    if (keys) take(action, keys);
                  }}
                >
                  {recording === action ? (
                    <span role="status">{t("shortcuts-press")}</span>
                  ) : keymap[action] ? (
                    <kbd>{keymap[action]}</kbd>
                  ) : (
                    <span className="text-fg-muted">{t("shortcuts-none")}</span>
                  )}
                </Button>
              </div>
              {conflict?.action === action && (
                <p role="alert" className="flex flex-wrap items-center gap-2 pb-1 text-warning">
                  {t("shortcuts-conflict", { keys: conflict.keys, other: label(conflict.other) })}
                  <Button onClick={() => save({ [action]: conflict.keys, [conflict.other]: "" })}>
                    {t("shortcuts-replace")}
                  </Button>
                  <Button variant="ghost" onClick={() => setConflict(undefined)}>
                    {t("collection-cancel")}
                  </Button>
                </p>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}
