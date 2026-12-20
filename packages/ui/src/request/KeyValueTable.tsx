import { createSignal, Index, Show } from "solid-js";
import { useApp } from "../context";
import { Icon } from "../icons";
import type { KeyValueDraft } from "./model";

let sequence = 0;

/** Tableau activable clé / valeur / description, avec édition en masse `nom: valeur`. */
export function KeyValueTable(props: {
  rows: readonly KeyValueDraft[];
  onChange(rows: KeyValueDraft[]): void;
  /** Noms proposés par l'autocomplétion native (datalist). */
  suggestions?: readonly string[];
  /** Autorise l'édition en masse (texte `nom: valeur` par ligne). */
  bulk?: boolean;
  label: string;
}) {
  const { t } = useApp().i18n;
  const [bulk, setBulk] = createSignal(false);
  const [bulkText, setBulkText] = createSignal("");
  const listId = `uf-kv-suggest-${++sequence}`;

  const update = (index: number, patch: Partial<KeyValueDraft>) => {
    props.onChange(props.rows.map((row, i) => (i === index ? { ...row, ...patch } : row)));
  };
  const remove = (index: number) => {
    props.onChange(props.rows.filter((_, i) => i !== index));
  };
  const add = () => {
    props.onChange([...props.rows, { name: "", value: "", enabled: true }]);
  };
  const toggleBulk = () => {
    if (!bulk()) {
      setBulkText(
        props.rows
          .filter((row) => row.enabled !== false && row.name !== "")
          .map((row) => `${row.name}: ${row.value ?? ""}`)
          .join("\n"),
      );
    }
    setBulk(!bulk());
  };
  const applyBulk = (text: string) => {
    setBulkText(text);
    const previous = props.rows;
    const rows: KeyValueDraft[] = [];
    for (const raw of text.split(/\r?\n/)) {
      const line = raw.trim();
      if (line === "" || line.startsWith("#")) continue;
      const at = line.indexOf(":");
      const name = (at < 0 ? line : line.slice(0, at)).trim();
      const value = at < 0 ? "" : line.slice(at + 1).trim();
      if (name === "") continue;
      const old = previous.find((row) => row.name === name);
      rows.push({ ...old, name, value, enabled: true });
    }
    props.onChange(rows);
  };

  return (
    <div class="uf-kv-wrap">
      <div class="uf-kv-toolbar">
        <Show when={props.bulk}>
          <button type="button" class="uf-link" aria-pressed={bulk()} onClick={toggleBulk}>
            {t("request-kv-bulk")}
          </button>
        </Show>
        <Show when={props.rows.length === 0}>
          <span class="uf-muted">{t("request-kv-empty")}</span>
        </Show>
      </div>
      <Show
        when={!bulk()}
        fallback={
          <div class="uf-kv-bulk">
            <p class="uf-muted">{t("request-kv-bulk-hint")}</p>
            <textarea
              class="uf-kv-bulk-text"
              aria-label={t("request-kv-bulk")}
              value={bulkText()}
              rows={Math.max(3, props.rows.length + 1)}
              onInput={(e) => applyBulk(e.currentTarget.value)}
              onKeyDown={(e) => {
                if ((e.ctrlKey || e.metaKey) && e.key === "Enter") e.stopPropagation();
              }}
            />
          </div>
        }
      >
        <table class="uf-kv">
          <thead>
            <tr>
              <th scope="col">
                <span class="uf-sr-only">{t("request-kv-enabled-column")}</span>
              </th>
              <th scope="col">{t("request-kv-name")}</th>
              <th scope="col">{t("request-kv-value")}</th>
              <th scope="col">{t("request-kv-description")}</th>
              <th scope="col">
                <span class="uf-sr-only">{t("request-kv-remove-column")}</span>
              </th>
            </tr>
          </thead>
          <tbody aria-label={props.label}>
            <Index each={props.rows}>
              {(row, index) => (
                <tr>
                  <td>
                    <input
                      type="checkbox"
                      checked={row().enabled !== false}
                      aria-label={t("request-kv-enabled", {
                        name: row().name || t("request-kv-unnamed"),
                      })}
                      onChange={(e) => update(index, { enabled: e.currentTarget.checked })}
                    />
                  </td>
                  <td>
                    <input
                      type="text"
                      value={row().name}
                      list={props.suggestions ? listId : undefined}
                      aria-label={t("request-kv-name")}
                      placeholder={t("request-kv-name")}
                      onInput={(e) => update(index, { name: e.currentTarget.value })}
                    />
                  </td>
                  <td>
                    <input
                      type="text"
                      value={row().value ?? ""}
                      aria-label={t("request-kv-value")}
                      placeholder={t("request-kv-value")}
                      onInput={(e) => update(index, { value: e.currentTarget.value })}
                    />
                  </td>
                  <td>
                    <input
                      type="text"
                      value={row().description ?? ""}
                      aria-label={t("request-kv-description")}
                      placeholder={t("request-kv-description")}
                      onInput={(e) => update(index, { description: e.currentTarget.value })}
                    />
                  </td>
                  <td>
                    <button
                      type="button"
                      class="uf-icon-button"
                      aria-label={t("request-kv-remove")}
                      title={t("request-kv-remove")}
                      onClick={() => remove(index)}
                    >
                      <Icon name="action.delete" />
                    </button>
                  </td>
                </tr>
              )}
            </Index>
          </tbody>
        </table>
        <button type="button" class="uf-link uf-kv-add" onClick={add}>
          <Icon name="action.new" /> {t("request-kv-add")}
        </button>
        <Show when={props.suggestions}>
          <datalist id={listId}>
            <Show when={props.suggestions} fallback={null}>
              {(suggestions) => suggestions().map((name) => <option value={name} />)}
            </Show>
          </datalist>
        </Show>
      </Show>
    </div>
  );
}
