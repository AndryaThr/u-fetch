import {
  Fragment,
  useLayoutEffect,
  useRef,
  useState,
  type ClipboardEvent,
  type ComponentProps,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "./button";
import { cn } from "./cn";
import { Input } from "./field";

/** Tableau de données ; une colonne `…-column` ou `…-actions` n'a de titre que pour les lecteurs d'écran. */
export function DataTable({
  columns,
  className,
  children,
  ...props
}: Omit<ComponentProps<"table">, "children"> & {
  /** Clés de traduction des titres. */
  columns: readonly string[];
  label?: string;
  children: ReactNode;
}) {
  const { t } = useApp().i18n;
  const { label, ...table } = props;
  return (
    <table className={cn("w-full", className)} aria-label={label} {...table}>
      <thead>
        <tr className="border-b border-border bg-bg-subtle text-left text-fg-muted">
          {columns.map((id) => {
            const silent = /-(column|actions)$/.test(id);
            return (
              <th
                key={id}
                scope="col"
                className={cn(
                  "h-7 px-2 text-[0.8em] font-semibold tracking-wide whitespace-nowrap uppercase",
                  silent && "w-8",
                )}
              >
                <span className={cn(silent && "sr-only")}>{t(id)}</span>
              </th>
            );
          })}
        </tr>
      </thead>
      <tbody>{children}</tbody>
    </table>
  );
}

/** Champ qui remplit sa cellule ; les traits du tableau en dessinent le bord. */
export function CellInput({ className, ...props }: ComponentProps<"input">) {
  return (
    <Input
      className={cn(
        "h-control w-full rounded-none border-transparent bg-transparent px-2 hover:border-border",
        className,
      )}
      {...props}
    />
  );
}

/** Case à cocher centrée dans sa cellule. */
export function CellCheck({ label, ...props }: ComponentProps<"input"> & { label: string }) {
  return (
    <td className="w-8 px-2 text-center">
      <input type="checkbox" className="align-middle" aria-label={label} title={label} {...props} />
    </td>
  );
}

const small =
  "inline-flex size-6 cursor-pointer items-center justify-center rounded-sm text-fg-muted";
const TEXT = 'input:not([type="checkbox"])';

/**
 * Lignes éditables : ajout par le bouton ou par Entrée sur la dernière, collage de
 * plusieurs lignes, ordre changé à la souris ou par Alt+↑ et Alt+↓. Une ligne ajoutée
 * n'existe pour l'appelant qu'à sa première saisie.
 */
export function RowsTable<T extends object>({
  label,
  columns,
  className,
  rows,
  blank,
  add,
  empty,
  tools,
  reorder = true,
  isOff,
  rowRef,
  parse,
  actions,
  problem,
  onChange,
  children,
}: {
  label: string;
  /** Clés de traduction des titres, sans ceux de la poignée et du retrait. */
  columns: readonly string[];
  className?: string;
  rows: readonly T[];
  /** Ligne ajoutée ; absent : les lignes sont imposées. */
  blank?: T;
  /** Textes du bouton d'ajout et du tableau vide. */
  add?: string;
  empty?: string;
  /** Boutons à droite de l'ajout. */
  tools?: ReactNode;
  reorder?: boolean;
  /** Ligne désactivée, donc atténuée. */
  isOff?(row: T): boolean;
  rowRef?(row: T): ((element: HTMLTableRowElement | null) => void) | undefined;
  /** Lignes d'un texte collé qui en contient plusieurs. */
  parse?(text: string): T[];
  /** Boutons d'une ligne, avant celui du retrait. */
  actions?(row: T): ReactNode;
  /** Erreur d'une ligne, affichée dessous. */
  problem?(index: number): ReactNode;
  onChange(rows: T[]): void;
  children(row: T, update: (patch: Partial<T>) => void, index: number): ReactNode;
}) {
  const { t } = useApp().i18n;
  const root = useRef<HTMLDivElement>(null);
  const [adding, setAdding] = useState(false);
  const [removed, setRemoved] = useState<{ row: T; index: number }>();
  const [dragged, setDragged] = useState<number>();
  const [over, setOver] = useState<number>();
  // Une identité par ligne, pour que le focus et l'état d'un champ suivent la sienne.
  const [ids, setIds] = useState<readonly number[]>([0]);
  if (ids.length !== rows.length + 1) {
    const next = ids.slice(0, rows.length + 1);
    while (next.length <= rows.length) next.push(Math.max(-1, ...next) + 1);
    setIds(next);
  }

  // Focus à poser une fois les lignes dessinées.
  const focus = useRef<(() => HTMLElement | null | undefined) | undefined>(undefined);
  useLayoutEffect(() => {
    focus.current?.()?.focus();
    focus.current = undefined;
  });
  const rowAt = (index: number) =>
    root.current?.querySelectorAll<HTMLElement>("[data-row]").item(index);

  const fixed = blank === undefined;
  const pending = !fixed && adding;
  const shown = pending ? [...rows, blank] : rows;
  const addRow = () => {
    focus.current = () => rowAt(rows.length)?.querySelector<HTMLElement>(TEXT);
    setAdding(true);
  };
  const update = (index: number, patch: Partial<T>) => {
    setRemoved(undefined);
    if (index < rows.length)
      return onChange(rows.map((row, i) => (i === index ? { ...row, ...patch } : row)));
    setAdding(false);
    onChange([...rows, { ...blank!, ...patch }]);
  };
  const remove = (index: number) => {
    const removeButton = (at: number) =>
      rowAt(at)?.querySelector<HTMLElement>("[data-remove]") ??
      root.current?.querySelector<HTMLElement>("[data-add]");
    focus.current = () => removeButton(index);
    if (index >= rows.length) return setAdding(false);
    setIds(ids.filter((_, i) => i !== index));
    setRemoved({ row: rows[index]!, index });
    onChange(rows.filter((_, i) => i !== index));
  };
  const restore = ({ row, index }: { row: T; index: number }) => {
    setRemoved(undefined);
    focus.current = () => rowAt(index)?.querySelector<HTMLElement>(TEXT);
    setIds([...ids.slice(0, index), Math.max(...ids) + 1, ...ids.slice(index)]);
    onChange([...rows.slice(0, index), row, ...rows.slice(index)]);
  };
  const move = (from: number, to: number) => {
    if (from === to || to < 0 || to >= rows.length || from >= rows.length) return;
    const field = document.activeElement;
    // Déplacer un élément du DOM peut lui retirer le focus.
    if (field instanceof HTMLElement && root.current?.contains(field)) focus.current = () => field;
    const moved = <V,>(list: readonly V[]) => {
      const next = [...list];
      next.splice(to, 0, ...next.splice(from, 1));
      return next;
    };
    setIds(moved(ids));
    onChange(moved(rows));
  };
  const onKeyDown = (e: KeyboardEvent, index: number) => {
    if (e.defaultPrevented) return;
    const step = { ArrowUp: -1, ArrowDown: 1 }[e.key];
    const { target } = e;
    if (e.altKey && step && reorder && !fixed && !(target instanceof HTMLSelectElement)) {
      e.preventDefault();
      move(index, index + step);
    } else if (
      e.key === "Enter" &&
      !(e.ctrlKey || e.altKey || e.metaKey || e.shiftKey || e.nativeEvent.isComposing) &&
      !fixed &&
      !pending &&
      index === rows.length - 1 &&
      target instanceof HTMLInputElement &&
      target.type !== "checkbox"
    ) {
      e.preventDefault();
      addRow();
    }
  };
  const onPaste = (e: ClipboardEvent, index: number) => {
    const text = e.clipboardData.getData("text/plain");
    if (fixed || !parse || !/\S[^\S\r\n]*\r?\n\s*\S/.test(text)) return;
    e.preventDefault();
    const pasted = parse(text);
    const row = rows[index];
    // Une ligne encore vide laisse sa place.
    const spare = !row || JSON.stringify(row) === JSON.stringify(blank);
    setAdding(false);
    onChange([...rows.slice(0, spare ? index : index + 1), ...pasted, ...rows.slice(index + 1)]);
  };

  const movable = reorder && !fixed && rows.length > 1;
  const heads = [
    ...(movable ? ["request-kv-move-column"] : []),
    ...columns,
    ...(fixed && !actions ? [] : ["request-kv-remove-column"]),
  ];
  return (
    <div ref={root} className="flex min-w-0 flex-col gap-2">
      {shown.length > 0 ? (
        <div className="overflow-x-auto rounded-md border border-border">
          <DataTable
            label={label}
            columns={heads}
            className={className}
            aria-description={movable ? t("request-kv-move-hint") : undefined}
          >
            {shown.map((row, index) => (
              <Fragment key={ids[index]}>
                <tr
                  data-row
                  ref={rowRef?.(row)}
                  data-off={isOff?.(row) || undefined}
                  className={cn(
                    "uf-line group border-b border-border last:border-b-0",
                    index === dragged && "opacity-50",
                    index === over &&
                      dragged !== undefined &&
                      index !== dragged &&
                      (index < dragged ? "uf-line-before" : "uf-line-after"),
                  )}
                  onKeyDown={(e) => onKeyDown(e, index)}
                  onPaste={(e) => onPaste(e, index)}
                  onDragOver={(e) => {
                    if (dragged === undefined || index >= rows.length) return;
                    e.preventDefault();
                    setOver(index);
                  }}
                  onDrop={(e) => {
                    if (dragged === undefined) return;
                    e.preventDefault();
                    move(dragged, index);
                  }}
                >
                  {movable && (
                    <td className="w-6 text-center align-middle">
                      {index < rows.length && (
                        <span
                          draggable
                          title={t("request-kv-move")}
                          className="inline-flex cursor-grab align-middle text-fg-muted opacity-0 group-hover:opacity-100"
                          onDragStart={(e) => {
                            e.dataTransfer.effectAllowed = "move";
                            e.dataTransfer.setData("text/plain", "");
                            setDragged(index);
                          }}
                          onDragEnd={() => {
                            setDragged(undefined);
                            setOver(undefined);
                          }}
                        >
                          <Icon name="action.move" className="size-3.5" />
                        </span>
                      )}
                    </td>
                  )}
                  {children(row, (patch) => update(index, patch), index)}
                  {(!fixed || actions) && (
                    <td className="w-8 px-1 text-center whitespace-nowrap">
                      {index < rows.length && actions?.(row)}
                      {!fixed && (
                        <button
                          type="button"
                          data-remove
                          className={cn(
                            small,
                            "opacity-0 group-hover:opacity-100 hover:text-danger focus-visible:opacity-100",
                          )}
                          aria-label={t("request-kv-remove")}
                          title={t("request-kv-remove")}
                          onClick={() => remove(index)}
                        >
                          <Icon name="action.delete" className="size-3.5" />
                        </button>
                      )}
                    </td>
                  )}
                </tr>
                {problem?.(index) && (
                  <tr className="border-b border-border last:border-b-0">
                    <td colSpan={heads.length} className="px-2 py-1">
                      {problem(index)}
                    </td>
                  </tr>
                )}
              </Fragment>
            ))}
          </DataTable>
        </div>
      ) : (
        <p className="text-fg-muted">{empty ?? t("request-kv-empty")}</p>
      )}
      {!fixed && (
        <div className="flex flex-wrap items-center gap-1">
          <Button data-add onClick={addRow}>
            <Icon name="action.new" />
            {add ?? t("request-kv-add")}
          </Button>
          {removed && removed.index <= rows.length && (
            <Button variant="ghost" onClick={() => restore(removed)}>
              <Icon name="action.reopen" />
              {t("request-kv-restore")}
            </Button>
          )}
          <span className="flex-1" />
          {tools}
        </div>
      )}
    </div>
  );
}
