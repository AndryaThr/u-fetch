import { useEffect, useState } from "react";
import type { EnvironmentsState, ResolvedVarView, TemplatePreview } from "../bindings";
import { useApp } from "../context";
import { cn } from "../ui/cn";

/** Variables de l'URL, avec leur valeur et leur origine, puis l'URL résolue. */
export function UrlVariables({
  collectionId,
  path,
  url,
  environments,
}: {
  collectionId: string;
  path: string;
  url: string;
  /** Un nouvel état (environnement activé, variable modifiée) relance le calcul. */
  environments?: EnvironmentsState;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [preview, setPreview] = useState<TemplatePreview>();
  const templated = url.includes("{{");
  useEffect(() => {
    if (!templated) return;
    let live = true;
    const timer = setTimeout(() => {
      transport
        .resolvePreview(collectionId, path, url)
        .then((value) => live && setPreview(value))
        .catch(() => live && setPreview(undefined));
    }, 200);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [transport, collectionId, path, url, templated, environments]);
  if (!templated || !preview?.refs.length) return null;

  const describe = ({ name, value, scope, scopeName }: ResolvedVarView) =>
    value === null || value === undefined
      ? t("variables-undefined", { name })
      : t("variables-hover", {
          name,
          value,
          scope: scope ? t(`variables-scope-${scope}`) : "",
          scopeName: scopeName ?? "",
        });
  return (
    <div
      className="flex min-w-0 items-center gap-1.5"
      aria-label={t("variables-preview")}
      role="group"
    >
      {preview.refs.map((ref, index) => (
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
      <span className="truncate font-editor text-fg-muted" title={preview.text}>
        {preview.text}
      </span>
    </div>
  );
}
