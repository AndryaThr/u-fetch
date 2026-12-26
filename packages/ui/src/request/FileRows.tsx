import { useApp } from "../context";
import { useVariableScope } from "../variables/scope";
import { PathField } from "../ui/path-field";
import { CellInput, RowsTable } from "../ui/table";

/** Fichier envoyé avec une requête, désigné par la clé `Name` (`variable`, `id`…). */
export type FileRow<Name extends string> = { [key in Name]: string } & {
  src: string;
  contentType?: string;
};

/** Liste de fichiers à envoyer. Libellés : `<prefix>`, `<prefix>-hint`, `<prefix>-src`… */
export function FileRows<Name extends string>({
  prefix,
  name,
  fallback,
  rows,
  onChange,
}: {
  prefix: string;
  name: Name;
  /** Nom d'une nouvelle ligne. */
  fallback: string;
  rows: readonly FileRow<Name>[];
  onChange(rows: FileRow<Name>[] | undefined): void;
}) {
  const { t } = useApp().i18n;
  const scope = useVariableScope();
  const columns = [name, "src", "contentType"] as const;
  const labelOf = (key: string) => `${prefix}-${key === "contentType" ? "type" : key}`;
  return (
    <section aria-label={t(prefix)} className="flex flex-col gap-2 p-3 pt-0">
      <h2 className="font-semibold">{t(prefix)}</h2>
      <p className="text-fg-muted">{t(`${prefix}-hint`)}</p>
      <RowsTable<FileRow<Name>>
        label={t(prefix)}
        columns={columns.map(labelOf)}
        rows={rows}
        blank={{ [name]: fallback, src: "" } as FileRow<Name>}
        add={t(`${prefix}-add`)}
        onChange={(next) => onChange(next.length ? next : undefined)}
      >
        {(row, update) =>
          columns.map((key) => (
            <td key={key}>
              {key === "src" ? (
                <PathField
                  as={CellInput}
                  collectionId={scope?.collectionId}
                  aria-label={t(labelOf(key))}
                  value={row.src}
                  onChange={(src) => update({ src } as Partial<FileRow<Name>>)}
                />
              ) : (
                <CellInput
                  aria-label={t(labelOf(key))}
                  value={(row as Partial<Record<string, string>>)[key] ?? ""}
                  onChange={(e) =>
                    update({
                      [key]: e.target.value || (key === "contentType" ? undefined : ""),
                    } as Partial<FileRow<Name>>)
                  }
                />
              )}
            </td>
          ))
        }
      </RowsTable>
    </section>
  );
}
