import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { useApp } from "../context";
import { Icon, type IconName } from "../icons";
import { cn } from "../ui/cn";
import { Dialog } from "../ui/dialog";
import { Input } from "../ui/field";

export interface PaletteEntry {
  id: string;
  /** Texte déjà traduit, sur lequel porte la recherche. */
  label: string;
  shortcut?: string;
  icon?: IconName;
  run(): void;
}

/** Palette `Ctrl+K` : recherche floue par le cœur, focus gardé dans le champ. */
export function CommandPalette({ entries, onClose }: { entries: PaletteEntry[]; onClose(): void }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const id = useId();
  // Figées à l'ouverture : la recherche porte sur une liste stable.
  const [items] = useState(entries);
  const [query, setQuery] = useState("");
  const [results, setResults] = useState(() =>
    items.map((entry) => ({ entry, positions: new Set<number>() })),
  );
  const [selected, setSelected] = useState(0);
  // Recherche dont `results` est la réponse ; `Entrée` attend celle en cours.
  const [answered, setAnswered] = useState("");
  const enter = useRef(false);

  const run = (entry: PaletteEntry | undefined) => {
    if (!entry) return;
    onClose();
    entry.run();
  };

  useEffect(() => {
    let current = true;
    enter.current = false;
    void transport
      .paletteSearch(
        query,
        items.map((e) => e.label),
      )
      .then((matches) => {
        if (!current) return; // une frappe plus récente l'emporte
        const found = matches.flatMap((m) => {
          const entry = items[m.index];
          return entry ? [{ entry, positions: new Set(m.positions) }] : [];
        });
        setResults(found);
        setSelected(0);
        setAnswered(query);
        if (enter.current) run(found[0]?.entry);
        enter.current = false;
      });
    return () => {
      current = false;
    };
  }, [query, items, transport]);

  const optionId = (index: number) => `${id}-${index}`;
  const onKeyDown = (e: KeyboardEvent) => {
    const count = results.length;
    if (e.key === "ArrowDown" && count) setSelected((selected + 1) % count);
    else if (e.key === "ArrowUp" && count) setSelected((selected - 1 + count) % count);
    else if (e.key === "Enter" && answered !== query) enter.current = true;
    else if (e.key === "Enter") run(results[selected]?.entry);
    else return;
    e.preventDefault();
  };

  return (
    <Dialog title={t("action-palette-open")} hideTitle onClose={onClose} className="gap-2 p-2">
      <Input
        autoFocus
        role="combobox"
        aria-expanded="true"
        aria-controls={`${id}-list`}
        aria-autocomplete="list"
        aria-activedescendant={results.length ? optionId(selected) : undefined}
        aria-label={t("action-palette-open")}
        placeholder={t("palette-placeholder")}
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        onKeyDown={onKeyDown}
      />
      <ul
        id={`${id}-list`}
        role="listbox"
        aria-label={t("palette-results")}
        className="min-h-0 overflow-auto"
      >
        {results.map(({ entry, positions }, index) => (
          <li
            key={entry.id}
            id={optionId(index)}
            role="option"
            aria-selected={index === selected}
            ref={(el) => {
              if (index === selected) el?.scrollIntoView?.({ block: "nearest" });
            }}
            className={cn(
              "flex h-control cursor-pointer items-center gap-2.5 rounded-md px-2.5",
              index === selected && "bg-bg-hover",
            )}
            onMouseMove={() => setSelected(index)}
            onClick={() => run(entry)}
          >
            {entry.icon ? (
              <Icon name={entry.icon} className="text-fg-muted" />
            ) : (
              <span className="size-icon shrink-0" />
            )}
            <span className="flex-1 truncate">
              {Array.from(entry.label, (char, i) =>
                positions.has(i) ? <mark key={i}>{char}</mark> : char,
              )}
            </span>
            {entry.shortcut && <kbd>{entry.shortcut}</kbd>}
          </li>
        ))}
      </ul>
      {results.length === 0 && <p className="px-2.5 py-3 text-fg-muted">{t("palette-empty")}</p>}
    </Dialog>
  );
}
