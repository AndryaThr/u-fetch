import { useEffect, useState } from "react";
import { useApp } from "../context";
import { bodyPath } from "./response";

/** Au-delà, l'aperçu prendrait trop de mémoire. */
export const MAX_FILE_PREVIEW = 100 * 1024 * 1024;

/** Image reçue. Dans un `<img>`, un SVG n'exécute rien et ne charge rien. */
export function ImageView({ execId, type, name }: { execId: number; type: string; name: string }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [url, setUrl] = useState<string>();
  const [size, setSize] = useState<string>();
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    const controller = new AbortController();
    let made: string | undefined;
    transport
      .readBody(bodyPath(execId), controller.signal)
      .then((response) => response.arrayBuffer())
      .then((bytes) => {
        if (controller.signal.aborted) return;
        made = URL.createObjectURL(new Blob([bytes], { type: type.split(";")[0]!.trim() }));
        setUrl(made);
      })
      .catch(() => !controller.signal.aborted && setFailed(true));
    return () => {
      controller.abort();
      if (made) URL.revokeObjectURL(made);
    };
  }, [transport, execId, type]);
  if (failed) {
    return (
      <p role="alert" className="p-3 text-danger">
        {t("preview-image-failed")}
      </p>
    );
  }
  return (
    <figure className="flex min-h-full flex-col items-center justify-center gap-2 p-3">
      {url && (
        <img
          src={url}
          alt={name}
          className="max-h-full max-w-full object-contain"
          onLoad={({ currentTarget: { naturalWidth, naturalHeight } }) =>
            setSize(`${naturalWidth} × ${naturalHeight}`)
          }
          onError={() => setFailed(true)}
        />
      )}
      <figcaption className="text-fg-muted">
        {size ?? t("request-response-loading-body")}
      </figcaption>
    </figure>
  );
}
