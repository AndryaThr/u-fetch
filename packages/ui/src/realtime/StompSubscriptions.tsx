import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "../ui/button";
import { Input, Select } from "../ui/field";
import type { ComposerProps } from "./Composer";
import type { StompSubscriptionDraft } from "./model";

const ACKS = ["auto", "client", "client-individual"] as const;

/** Abonnements STOMP : pris à l'ouverture, puis un par un à la main. */
export function StompSubscriptions({ draft, edit, canSend, onSend }: ComposerProps) {
  const { t } = useApp().i18n;
  const rows = draft.stomp?.subscriptions ?? [];
  const write = (subscriptions: StompSubscriptionDraft[]) =>
    edit((d) => ({ ...d, stomp: { ...d.stomp, subscriptions } }));
  return (
    <div className="flex flex-col gap-2 p-3">
      <p className="text-fg-muted">{t("stomp-subscriptions-hint")}</p>
      {rows.map((row, index) => {
        const patch = (change: Partial<StompSubscriptionDraft>) =>
          write(rows.map((old, i) => (i === index ? { ...old, ...change } : old)));
        return (
          <div key={index} className="flex flex-wrap items-center gap-2">
            <Input
              className="min-w-32 flex-1 font-editor"
              aria-label={t("stomp-destination")}
              placeholder={t("stomp-destination")}
              value={row.destination}
              onChange={(e) => patch({ destination: e.target.value })}
            />
            <Select
              aria-label={t("stomp-ack-mode")}
              title={t("stomp-ack-mode")}
              value={row.ack ?? "auto"}
              onChange={(e) => patch({ ack: e.target.value as StompSubscriptionDraft["ack"] })}
            >
              {ACKS.map((ack) => (
                <option key={ack} value={ack}>
                  {t(`stomp-ack-${ack}`)}
                </option>
              ))}
            </Select>
            {(row.ack ?? "auto") !== "auto" && (
              <label className="flex items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={row.autoAck !== false}
                  onChange={(e) => patch({ autoAck: e.target.checked })}
                />
                {t("stomp-auto-ack")}
              </label>
            )}
            <Button
              disabled={!canSend || !row.destination}
              onClick={() => onSend({ kind: "subscribe", value: row })}
            >
              {t("mqtt-subscribe")}
            </Button>
            <Button
              disabled={!canSend || !row.destination}
              onClick={() => onSend({ kind: "unsubscribe", value: row.destination })}
            >
              {t("mqtt-unsubscribe")}
            </Button>
            <Button
              variant="ghost"
              size="icon"
              aria-label={t("mqtt-subscription-remove")}
              title={t("mqtt-subscription-remove")}
              onClick={() => write(rows.filter((_, i) => i !== index))}
            >
              <Icon name="action.delete" />
            </Button>
          </div>
        );
      })}
      <Button className="self-start" onClick={() => write([...rows, { destination: "" }])}>
        <Icon name="action.new" />
        {t("mqtt-subscription-add")}
      </Button>
    </div>
  );
}
