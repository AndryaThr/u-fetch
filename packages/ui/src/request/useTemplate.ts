import { useCallback, useEffect, useMemo, useState } from "react";
import type { ResolvedVarView, TemplatePreview } from "../bindings";
import type { VariablesView } from "../editor/variables";
import { useApp } from "../context";
import { useSignal } from "../reactive";

const NO_REFS: readonly ResolvedVarView[] = [];

/** Variables d'un gabarit `{{nom}}` : texte rendu, références décrites et noms à proposer. */
export function useTemplate(
  collectionId: string,
  path: string,
  template: string,
): VariablesView & { text?: string } {
  const { i18n, language, transport, environments } = useApp();
  // Un nouvel état (environnement activé, variable modifiée) relance le calcul.
  const known = useSignal(environments.get(collectionId).state);
  const [preview, setPreview] = useState<TemplatePreview>();
  const templated = template.includes("{{");

  useEffect(() => {
    if (!templated) return;
    let live = true;
    const timer = setTimeout(() => {
      transport
        .resolvePreview(collectionId, path, template)
        .then((value) => live && setPreview(value))
        .catch(() => live && setPreview(undefined));
    }, 200);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [transport, collectionId, path, template, templated, known]);

  const names = useMemo(() => {
    const active = known?.environments.find((env) => env.active)?.variables ?? [];
    const usable = [...active, ...(known?.collection ?? [])].filter((v) => v.enabled);
    return [...new Set([...usable, ...(known?.globals ?? [])].map((v) => v.name))].sort();
  }, [known]);

  const describe = useCallback(
    ({ name, value, scope, scopeName }: ResolvedVarView) =>
      value === null || value === undefined
        ? i18n.t("variables-undefined", { name })
        : i18n.t("variables-hover", {
            name,
            value,
            scope: scope ? i18n.t(`variables-scope-${scope}`) : "",
            scopeName: scopeName ?? "",
          }),
    // `i18n` garde la même identité : c'est la langue qui périme les textes.
    // oxlint-disable-next-line react-hooks/exhaustive-deps
    [i18n, language],
  );

  const shown = templated ? preview : undefined;
  return { refs: shown?.refs ?? NO_REFS, text: shown?.text, names, describe };
}
