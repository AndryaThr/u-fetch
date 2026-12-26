import { useEffect, useRef, useState } from "react";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
import { ErrorText } from "../ui/notice";
import { RichText } from "./RichText";

const SAVE_DELAY = 500;

/** Description d'un dossier, ou de la collection (`path` nul) : lue et écrite dans son fichier. */
export function FolderDescription({
  collectionId,
  path,
  className,
}: {
  collectionId: string;
  path: string | null;
  className?: string;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [docs, setDocs] = useState<string>();
  const [error, setError] = useState<CoreError>();
  const waiting = useRef<{ timer: ReturnType<typeof setTimeout>; write(): void }>(undefined);

  useEffect(() => {
    let live = true;
    transport.folderDocs(collectionId, path).then(
      (text) => live && setDocs(text),
      (reason: CoreError) => live && setError(reason),
    );
    return () => {
      live = false;
      // Dernière frappe avant de quitter l'écran.
      clearTimeout(waiting.current?.timer);
      waiting.current?.write();
      waiting.current = undefined;
    };
  }, [transport, collectionId, path]);

  const edit = (text: string) => {
    setDocs(text);
    clearTimeout(waiting.current?.timer);
    const write = () => {
      waiting.current = undefined;
      transport.folderDocsSave(collectionId, path, text).then(() => setError(undefined), setError);
    };
    waiting.current = { timer: setTimeout(write, SAVE_DELAY), write };
  };

  return (
    <div className={className}>
      <ErrorText error={error} />
      {docs !== undefined && (
        <RichText
          label={t("description-title")}
          add={t("description-add")}
          collectionId={collectionId}
          value={docs}
          onChange={edit}
        />
      )}
    </div>
  );
}
