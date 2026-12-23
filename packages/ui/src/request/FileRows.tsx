import { useApp } from "../context";
import { Button } from "../ui/button";
import { Input } from "../ui/field";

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
  const set = (next: FileRow<Name>[]) => onChange(next.length ? next : undefined);
  const patch = (index: number, change: Partial<Record<string, string>>) =>
    set(rows.map((row, at) => (at === index ? { ...row, ...change } : row)));
  const cell = (index: number, key: string, className: string) => (
    <Input
      className={className}
      aria-label={t(`${prefix}-${key === "contentType" ? "type" : key}`)}
      placeholder={t(`${prefix}-${key === "contentType" ? "type" : key}`)}
      value={(rows[index] as Partial<Record<string, string>>)[key] ?? ""}
      onChange={(e) =>
        patch(index, {
          [key]: e.target.value || (key === "contentType" ? undefined : ""),
        })
      }
    />
  );
  return (
    <section aria-label={t(prefix)} className="flex flex-col gap-2 p-3 pt-0">
      <h2 className="font-semibold">{t(prefix)}</h2>
      <p className="text-fg-muted">{t(`${prefix}-hint`)}</p>
      {rows.map((_, index) => (
        <div key={index} className="flex flex-wrap gap-2">
          {cell(index, name, "flex-1")}
          {cell(index, "src", "flex-2")}
          {cell(index, "contentType", "flex-1")}
          <Button onClick={() => set(rows.filter((_, at) => at !== index))}>
            {t(`${prefix}-remove`)}
          </Button>
        </div>
      ))}
      <Button
        className="self-start"
        onClick={() => set([...rows, { [name]: fallback, src: "" } as FileRow<Name>])}
      >
        {t(`${prefix}-add`)}
      </Button>
    </section>
  );
}
