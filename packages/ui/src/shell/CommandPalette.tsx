import {
  createEffect,
  createSignal,
  createUniqueId,
  For,
  on,
  onCleanup,
  onMount,
  Show,
} from "solid-js";
import { useApp } from "../context";
import { Icon, type IconName } from "../icons";

export interface PaletteEntry {
  id: string;
  /** Texte déjà traduit, sur lequel porte la recherche. */
  label: string;
  shortcut?: string;
  icon?: IconName;
  run(): void;
}

interface Result {
  entry: PaletteEntry;
  positions: ReadonlySet<number>;
}

/**
 * Palette `Ctrl+K` : boîte de dialogue modale, recherche floue par le cœur.
 * Le focus reste dans le champ (piège) et revient à l'élément d'origine à la fermeture.
 */
export function CommandPalette(props: { entries: PaletteEntry[]; onClose(): void }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const id = createUniqueId();
  const [query, setQuery] = createSignal("");
  const [results, setResults] = createSignal<Result[]>(
    props.entries.map((entry) => ({ entry, positions: new Set() })),
  );
  const [selected, setSelected] = createSignal(0);
  const previous = document.activeElement as HTMLElement | null;
  let request = 0;

  onCleanup(() => previous?.focus?.());

  createEffect(
    on(query, async (q) => {
      const n = ++request;
      const matches = await transport.paletteSearch(
        q,
        props.entries.map((e) => e.label),
      );
      if (n !== request) return; // une frappe plus récente l'emporte
      setResults(
        matches.flatMap((m) => {
          const entry = props.entries[m.index];
          return entry ? [{ entry, positions: new Set(m.positions) }] : [];
        }),
      );
      setSelected(0);
    }),
  );

  const run = (result: Result | undefined) => {
    if (!result) return;
    props.onClose();
    result.entry.run();
  };

  const onKeyDown = (e: KeyboardEvent) => {
    const count = results().length;
    switch (e.key) {
      case "ArrowDown":
        if (count) setSelected((s) => (s + 1) % count);
        break;
      case "ArrowUp":
        if (count) setSelected((s) => (s - 1 + count) % count);
        break;
      case "Enter":
        run(results()[selected()]);
        break;
      case "Escape":
        props.onClose();
        break;
      case "Tab":
        break; // seul élément focalisable : le focus ne sort pas
      default:
        return;
    }
    e.preventDefault();
    e.stopPropagation();
  };

  const optionId = (index: number) => `${id}-option-${index}`;

  return (
    <div class="uf-backdrop" onMouseDown={(e) => e.target === e.currentTarget && props.onClose()}>
      <div class="uf-palette" role="dialog" aria-modal="true" aria-label={t("action-palette-open")}>
        <input
          ref={(input) => onMount(() => input.focus())}
          class="uf-palette-input"
          role="combobox"
          aria-expanded="true"
          aria-controls={`${id}-list`}
          aria-autocomplete="list"
          aria-activedescendant={results().length ? optionId(selected()) : undefined}
          aria-label={t("action-palette-open")}
          placeholder={t("palette-placeholder")}
          value={query()}
          onInput={(e) => setQuery(e.currentTarget.value)}
          onKeyDown={onKeyDown}
        />
        <ul
          id={`${id}-list`}
          class="uf-palette-list"
          role="listbox"
          aria-label={t("palette-results")}
        >
          <For each={results()}>
            {(result, index) => (
              <li
                id={optionId(index())}
                role="option"
                aria-selected={index() === selected()}
                class="uf-palette-option"
                onMouseMove={() => setSelected(index())}
                onClick={() => run(result)}
              >
                <Show when={result.entry.icon}>{(icon) => <Icon name={icon()} />}</Show>
                <span class="uf-palette-label">
                  <For each={Array.from(result.entry.label)}>
                    {(char, i) => (result.positions.has(i()) ? <mark>{char}</mark> : char)}
                  </For>
                </span>
                <Show when={result.entry.shortcut}>{(keys) => <kbd>{keys()}</kbd>}</Show>
              </li>
            )}
          </For>
        </ul>
        <Show when={results().length === 0}>
          <p class="uf-palette-empty">{t("palette-empty")}</p>
        </Show>
      </div>
    </div>
  );
}
