import { useId, useState } from "react";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Textarea } from "../ui/field";
import type { KeyValueDraft } from "./model";

const cell =
  "h-row w-full min-w-0 rounded-sm border border-transparent bg-transparent px-2 placeholder:text-fg-muted hover:border-border";

/**
 * Texte `nom: valeur` par ligne → lignes, champs annexes conservés par nom. Un `#` en
 * tête désactive la ligne.
 */
function parseBulk(text: string, previous: readonly KeyValueDraft[]): KeyValueDraft[] {
  return text.split(/\r?\n/).flatMap((raw) => {
    const enabled = !raw.trim().startsWith("#");
    const line = raw.trim().replace(/^#\s*/, "");
    const at = line.indexOf(":");
    const name = (at < 0 ? line : line.slice(0, at)).trim();
    if (name === "") return [];
    const value = at < 0 ? "" : line.slice(at + 1).trim();
    return [{ ...previous.find((row) => row.name === name), name, value, enabled }];
  });
}

/**
 * Tableau activable nom / valeur / description. La dernière ligne, vide, sert à
 * ajouter : y écrire crée la ligne. `fixed` : noms imposés (paramètres de chemin).
 */
export function KeyValueTable({
  rows,
  onChange,
  suggestions,
  fixed = false,
  label,
  onBlame,
}: {
  rows: readonly KeyValueDraft[];
  onChange(rows: KeyValueDraft[]): void;
  suggestions?: readonly string[];
  fixed?: boolean;
  label: string;
  /** Ouvre l'historique du champ nommé par `name`. */
  onBlame?(name: string): void;
}) {
  const { t } = useApp().i18n;
  const listId = useId();
  const [bulk, setBulk] = useState<string>();

  const update = (index: number, patch: Partial<KeyValueDraft>) =>
    onChange(
      index < rows.length
        ? rows.map((row, i) => (i === index ? { ...row, ...patch } : row))
        : [...rows, { name: "", value: "", enabled: true, ...patch }],
    );
  const toggleBulk = () =>
    setBulk(
      bulk === undefined
        ? rows
            .filter((row) => row.name !== "")
            .map((row) => `${row.enabled === false ? "# " : ""}${row.name}: ${row.value ?? ""}`)
            .join("\n")
        : undefined,
    );
  const shown: readonly KeyValueDraft[] = fixed ? rows : [...rows, { name: "" }];

  return (
    <div className="relative flex flex-col gap-2">
      {!fixed && (
        <Button
          variant="ghost"
          className="absolute top-0 right-0 h-row"
          aria-pressed={bulk !== undefined}
          onClick={toggleBulk}
        >
          {t("request-kv-bulk")}
        </Button>
      )}
      {bulk === undefined ? (
        <table className="w-full min-w-90 table-fixed" aria-label={label}>
          <thead>
            <tr className="border-b border-border text-left text-fg-muted">
              <th scope="col" className="w-8">
                <span className="sr-only">{t("request-kv-enabled-column")}</span>
              </th>
              {(["name", "value", "description"] as const).map((column) => (
                <th key={column} scope="col" className="h-row px-2 font-normal">
                  {t(`request-kv-${column}`)}
                </th>
              ))}
              <th scope="col" className="w-8">
                <span className="sr-only">{t("request-kv-remove-column")}</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {shown.map((row, index) => {
              const real = index < rows.length;
              return (
                <tr
                  key={index}
                  className={cn(
                    "group border-b border-border",
                    row.enabled === false && "text-fg-muted",
                  )}
                >
                  <td className="text-center align-middle">
                    {real && (
                      <input
                        type="checkbox"
                        className="align-middle"
                        checked={row.enabled !== false}
                        aria-label={t("request-kv-enabled", {
                          name: row.name || t("request-kv-unnamed"),
                        })}
                        onChange={(e) => update(index, { enabled: e.target.checked })}
                      />
                    )}
                  </td>
                  {(["name", "value", "description"] as const).map((column) => (
                    <td key={column} className="py-0.5">
                      <input
                        type="text"
                        spellCheck={false}
                        autoComplete="off"
                        className={cell}
                        readOnly={fixed && column === "name"}
                        list={column === "name" && suggestions ? listId : undefined}
                        aria-label={t(`request-kv-${column}`)}
                        placeholder={real ? undefined : t(`request-kv-${column}`)}
                        value={row[column] ?? ""}
                        onChange={(e) => update(index, { [column]: e.target.value })}
                      />
                    </td>
                  ))}
                  <td className="text-center whitespace-nowrap">
                    {real && onBlame && row.name !== "" && (
                      <button
                        type="button"
                        className="inline-flex size-6 cursor-pointer items-center justify-center rounded-sm text-fg-muted hover:text-accent"
                        aria-label={`${t("git-blame-field")} ${row.name}`}
                        title={t("git-blame-field")}
                        onClick={() => onBlame(row.name)}
                      >
                        <Icon name="app.history" className="size-3.5" />
                      </button>
                    )}
                    {real && !fixed && (
                      <button
                        type="button"
                        className="inline-flex size-6 cursor-pointer items-center justify-center rounded-sm text-fg-muted opacity-0 group-hover:opacity-100 hover:text-danger focus-visible:opacity-100"
                        aria-label={t("request-kv-remove")}
                        title={t("request-kv-remove")}
                        onClick={(e) => {
                          // Dernière ligne : ce bouton disparaît, le focus passe à la ligne d'ajout.
                          if (index === rows.length - 1) {
                            e.currentTarget
                              .closest("tr")
                              ?.querySelector<HTMLElement>('input[type="text"]')
                              ?.focus();
                          }
                          onChange(rows.filter((_, i) => i !== index));
                        }}
                      >
                        <Icon name="action.delete" className="size-3.5" />
                      </button>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      ) : (
        <>
          <p className="flex min-h-row items-center pr-28 text-fg-muted">
            {t("request-kv-bulk-hint")}
          </p>
          <Textarea
            className="w-full font-editor"
            aria-label={t("request-kv-bulk")}
            rows={Math.max(6, rows.length + 2)}
            value={bulk}
            onChange={(e) => {
              setBulk(e.target.value);
              onChange(parseBulk(e.target.value, rows));
            }}
          />
        </>
      )}
      {suggestions && (
        <datalist id={listId}>
          {suggestions.map((name) => (
            <option key={name} value={name} />
          ))}
        </datalist>
      )}
    </div>
  );
}
