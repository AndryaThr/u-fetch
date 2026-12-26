import type { Change, ItemDiff } from "../bindings";
import { useApp } from "../context";
import type { I18n } from "../i18n";
import { cn } from "../ui/cn";

/** Nom traduit d'un champ : « Header « X-Trace » · value ». */
export function placeName(
  { t }: I18n,
  { field, name, rest }: { field: string; name?: string | null; rest: string },
): string {
  const id = `diff-field-${field}`;
  const label = t(id) === id ? field : t(id);
  const named = name ? t("diff-named", { field: label, name }) : label;
  return rest ? `${named} · ${rest}` : named;
}

/** Champ sans son détail : `headers[X-Trace].value` → « En-tête « X-Trace » ». */
export function fieldLabel(i18n: I18n, path: string): string {
  const [, field = path, name] = /^(\w+)(?:\[([^\]]*)\])?/.exec(path) ?? [];
  // Un rang n'est pas un nom.
  return placeName(i18n, { field, name: /^\d*$/.test(name ?? "") ? null : name, rest: "" });
}

export function Patch({ text }: { text: string }) {
  return (
    <pre data-zone="output" tabIndex={0} className="overflow-x-auto p-2 font-output">
      {text.split("\n").map((line, index) => (
        <span
          key={index}
          className={cn(
            "block min-h-[1lh]",
            /^\+(?!\+\+)/.test(line) && "text-success",
            /^-(?!--)/.test(line) && "text-danger",
          )}
        >
          {line}
        </span>
      ))}
    </pre>
  );
}

const COLOR = { added: "text-success", removed: "text-danger", modified: "text-warning" };

/** Changements champ par champ d'un élément (plan 36). */
export function ChangeList({ changes }: { changes: readonly Change[] }) {
  const { i18n } = useApp();
  const { t } = i18n;
  if (changes.length === 0) return <p className="text-fg-muted">{t("diff-same")}</p>;
  return (
    <ul className="flex flex-col gap-1">
      {changes.map((change) => (
        <li key={`${change.kind} ${change.path}`}>
          <p className="flex flex-wrap items-baseline gap-x-2">
            <span className={cn("font-semibold", COLOR[change.kind])}>
              {t(`diff-${change.kind}`)}
            </span>
            <span>{placeName(i18n, change)}</span>
            {change.patch ? (
              <span className="text-fg-muted">
                {t("diff-lines", { count: Math.max(change.additions, change.deletions) })}
              </span>
            ) : (
              <code className="min-w-0 break-all whitespace-pre-wrap">
                {[change.before, change.after].filter((value) => value != null).join(" → ")}
              </code>
            )}
          </p>
          {change.patch && <Patch text={change.patch} />}
        </li>
      ))}
    </ul>
  );
}

/** Fichiers modifiés : les champs d'abord, le diff du fichier à la demande. */
export function ItemDiffs({ items }: { items: readonly ItemDiff[] }) {
  const { t } = useApp().i18n;
  if (items.length === 0) return <p className="text-fg-muted">{t("git-diff-empty")}</p>;
  return items.map(({ file, changes }) => (
    <details key={file.path} open={items.length < 10}>
      <summary className="cursor-pointer">
        {`${file.status} ${file.oldPath ? `${file.oldPath} → ` : ""}${file.path} `}
        <span className="text-fg-muted">{`+${file.additions} −${file.deletions}`}</span>
      </summary>
      <div className="flex flex-col gap-1 pl-4">
        {changes && <ChangeList changes={changes} />}
        {file.binary ? (
          <p className="text-fg-muted">{t("git-binary")}</p>
        ) : changes ? (
          <details>
            <summary className="cursor-pointer text-fg-muted">{t("diff-raw")}</summary>
            <Patch text={file.patch} />
          </details>
        ) : (
          <Patch text={file.patch} />
        )}
      </div>
    </details>
  ));
}
