import { useId, useState, type ReactNode } from "react";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "../ui/button";
import { Textarea } from "../ui/field";
import { CellCheck, CellInput, RowsTable } from "../ui/table";
import type { KeyValueDraft } from "./model";

/**
 * Texte `nom: valeur` par ligne (ou deux colonnes d'un tableur) → lignes, champs
 * annexes conservés par nom. Un `#` en tête désactive la ligne.
 */
function parseBulk(text: string, previous: readonly KeyValueDraft[]): KeyValueDraft[] {
  return text.split(/\r?\n/).flatMap((raw) => {
    const enabled = !raw.trim().startsWith("#");
    const line = raw.trim().replace(/^#\s*/, "");
    const at = line.search(/[:\t]/);
    const name = (at < 0 ? line : line.slice(0, at)).trim();
    if (name === "") return [];
    const value = at < 0 ? "" : line.slice(at + 1).trim();
    return [{ ...previous.find((row) => row.name === name), name, value, enabled }];
  });
}

/**
 * Tableau activable nom / valeur, avec une description affichée à la demande.
 * `fixed` : noms imposés (paramètres de chemin).
 */
export function KeyValueTable({
  rows,
  onChange,
  suggestions,
  fixed = false,
  label,
  noun,
  onBlame,
  problem,
}: {
  rows: readonly KeyValueDraft[];
  onChange(rows: KeyValueDraft[]): void;
  suggestions?: readonly string[];
  fixed?: boolean;
  label: string;
  /** Ce qu'est une ligne, pour le bouton d'ajout et le tableau vide. */
  noun?: "param" | "header" | "field";
  /** Ouvre l'historique du champ nommé par `name`. */
  onBlame?(name: string): void;
  /** Erreur d'une ligne, affichée dessous. */
  problem?(index: number): ReactNode;
}) {
  const { t } = useApp().i18n;
  const listId = useId();
  const [bulk, setBulk] = useState<string>();
  const [described, setDescribed] = useState(false);
  const written = rows.some((row) => row.description);
  const columns = (["name", "value", "description"] as const).filter(
    (column) => column !== "description" || described || written,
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
  const tools = (
    <>
      {bulk === undefined && !written && (
        <Button
          variant="ghost"
          aria-pressed={described}
          onClick={() => setDescribed((value) => !value)}
        >
          {t("request-kv-descriptions")}
        </Button>
      )}
      <Button variant="ghost" aria-pressed={bulk !== undefined} onClick={toggleBulk}>
        {t("request-kv-bulk")}
      </Button>
    </>
  );

  if (bulk !== undefined)
    return (
      <div className="flex flex-col gap-2">
        <p className="text-fg-muted">{t("request-kv-bulk-hint")}</p>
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
        <div className="flex justify-end">{tools}</div>
      </div>
    );
  return (
    <>
      <RowsTable<KeyValueDraft>
        label={label}
        className="min-w-90 table-fixed"
        columns={["request-kv-enabled-column", ...columns.map((column) => `request-kv-${column}`)]}
        rows={rows}
        blank={fixed ? undefined : { name: "", value: "", enabled: true }}
        add={noun && t(`request-kv-add-${noun}`)}
        empty={noun && t(`request-kv-empty-${noun}`)}
        tools={tools}
        isOff={(row) => row.enabled === false}
        parse={(text) => parseBulk(text, [])}
        actions={
          onBlame &&
          (({ name }) =>
            name !== "" && (
              <button
                type="button"
                className="inline-flex size-6 cursor-pointer items-center justify-center rounded-sm text-fg-muted opacity-0 group-hover:opacity-100 hover:text-accent focus-visible:opacity-100"
                aria-label={`${t("git-blame-field")} ${name}`}
                title={t("git-blame-field")}
                onClick={() => onBlame(name)}
              >
                <Icon name="app.history" className="size-3.5" />
              </button>
            ))
        }
        problem={problem}
        onChange={onChange}
      >
        {(row, update) => (
          <>
            <CellCheck
              checked={row.enabled !== false}
              label={t("request-kv-enabled", { name: row.name || t("request-kv-unnamed") })}
              onChange={(e) => update({ enabled: e.target.checked })}
            />
            {columns.map((column) => (
              <td key={column}>
                <CellInput
                  readOnly={fixed && column === "name"}
                  list={column === "name" && suggestions ? listId : undefined}
                  aria-label={t(`request-kv-${column}`)}
                  value={row[column] ?? ""}
                  onChange={(e) => update({ [column]: e.target.value })}
                />
              </td>
            ))}
          </>
        )}
      </RowsTable>
      {suggestions && (
        <datalist id={listId}>
          {suggestions.map((name) => (
            <option key={name} value={name} />
          ))}
        </datalist>
      )}
    </>
  );
}
