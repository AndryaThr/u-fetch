import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog } from "../ui/dialog";
import { AssistantChat } from "./AssistantChat";

/** Assistant de la collection, chargé à la demande. */
export default function AssistantDialog({
  collectionId,
  onClose,
}: {
  collectionId: string;
  onClose(): void;
}) {
  const { t } = useApp().i18n;
  return (
    <Dialog title={t("assistant-title")} onClose={onClose} className="w-[min(780px,94vw)]">
      <AssistantChat collectionId={collectionId}>
        <Button onClick={onClose}>{t("assistant-close")}</Button>
      </AssistantChat>
    </Dialog>
  );
}
