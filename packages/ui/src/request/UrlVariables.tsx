import { useEffect, useState } from "react";
import { useApp } from "../context";
import { useSignal } from "../reactive";

/** URL après remplacement des variables, si elle en contient. */
export function UrlVariables({
  collectionId,
  path,
  url,
}: {
  collectionId: string;
  path: string;
  url: string;
}) {
  const { i18n, transport, environments } = useApp();
  // Un nouvel état (environnement activé, variable modifiée) relance le calcul.
  const known = useSignal(environments.get(collectionId).state);
  const [resolved, setResolved] = useState<{ url: string; text: string }>();
  const templated = url.includes("{{");
  useEffect(() => {
    if (!templated) return;
    let live = true;
    const timer = setTimeout(() => {
      transport.resolvePreview(collectionId, path, url).then(
        ({ text }) => live && setResolved({ url, text }),
        () => live && setResolved(undefined),
      );
    }, 200);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [transport, collectionId, path, url, templated, known]);
  const text = templated ? resolved?.text : undefined;
  if (!text || text === resolved?.url) return null;
  return (
    <p
      role="group"
      aria-label={i18n.t("variables-preview")}
      title={text}
      className="truncate font-editor text-fg-muted select-text"
    >
      {text}
    </p>
  );
}
