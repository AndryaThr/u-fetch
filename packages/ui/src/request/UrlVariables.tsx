import { useApp } from "../context";
import { cn } from "../ui/cn";
import { useTemplate } from "./useTemplate";

/** Variables de l'URL, avec leur valeur et leur origine, puis l'URL résolue. */
export function UrlVariables({
  collectionId,
  path,
  url,
}: {
  collectionId: string;
  path: string;
  url: string;
}) {
  const { t } = useApp().i18n;
  const { refs, text, describe } = useTemplate(collectionId, path, url);
  if (refs.length === 0) return null;
  return (
    <div
      className="flex min-w-0 items-center gap-1.5"
      aria-label={t("variables-preview")}
      role="group"
    >
      {refs.map((ref, index) => (
        <span
          key={index}
          title={describe(ref)}
          className={cn(
            "shrink-0 rounded-full border px-2",
            ref.value === null || ref.value === undefined
              ? "border-danger text-danger"
              : "border-border text-accent",
          )}
        >
          {ref.name}
        </span>
      ))}
      <span className="truncate font-editor text-fg-muted" title={text}>
        {text}
      </span>
    </div>
  );
}
