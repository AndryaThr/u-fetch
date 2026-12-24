import { useApp } from "../context";
import { Icon } from "../icons";
import { bar, Saved, useSaved, type ComposerProps } from "../realtime/Composer";
import { readPath, type PublishDraft } from "../realtime/model";
import { KeyValueTable } from "../request/KeyValueTable";
import { TemplateEditor } from "../request/TemplateEditor";
import { Button } from "../ui/button";
import { Input, Select } from "../ui/field";

function QosSelect({ value = 0, onChange }: { value?: number; onChange(qos: number): void }) {
  const { t } = useApp().i18n;
  return (
    <Select
      aria-label={t("mqtt-qos")}
      title={t("mqtt-qos")}
      value={value}
      onChange={(e) => onChange(Number(e.target.value))}
    >
      {[0, 1, 2].map((qos) => (
        <option key={qos} value={qos}>
          {`QoS ${qos}`}
        </option>
      ))}
    </Select>
  );
}

/** Publication enregistrée : topic, QoS, retain, propriétés MQTT 5 et contenu (plan 48). */
export function PublishComposer(props: ComposerProps) {
  const { collectionId, path, draft, canSend, onSend } = props;
  const { t } = useApp().i18n;
  const {
    item,
    patch,
    bar: saved,
  } = useSaved<PublishDraft>(props, "publishes", "message", { topic: "" });
  const property = (name: keyof NonNullable<PublishDraft["properties"]>, value: unknown) =>
    patch({
      properties: { ...item.properties, [name]: value },
    });
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className={bar}>
        <Saved {...saved} />
      </div>
      <div className={bar}>
        <Input
          className="w-32"
          aria-label={t("realtime-message-name")}
          placeholder={t("realtime-message-name")}
          value={item.name ?? ""}
          onChange={(e) => patch({ name: e.target.value || undefined })}
        />
        <Input
          className="min-w-32 flex-1 font-editor"
          aria-label={t("mqtt-topic")}
          placeholder={t("mqtt-topic")}
          value={item.topic}
          onChange={(e) => patch({ topic: e.target.value })}
        />
        <QosSelect value={item.qos} onChange={(qos) => patch({ qos })} />
        <label className="flex items-center gap-1.5" title={t("mqtt-retain-hint")}>
          <input
            type="checkbox"
            checked={item.retain === true}
            onChange={(e) => patch({ retain: e.target.checked })}
          />
          {t("mqtt-retain")}
        </label>
        <Button
          variant="primary"
          disabled={!canSend || !item.topic}
          onClick={() => onSend({ kind: "publish", value: item })}
        >
          <Icon name="action.send" />
          {t("mqtt-publish")}
        </Button>
      </div>
      {String(draft.version ?? "5") === "5" && (
        <details key={saved.selected} className="shrink-0 border-b border-border p-2">
          <summary className="cursor-pointer">{t("mqtt-properties")}</summary>
          <div className="flex max-h-64 flex-col gap-2 overflow-auto pt-2">
            <div className="flex flex-wrap gap-2">
              {(["contentType", "responseTopic", "correlationData"] as const).map((name) => (
                <Input
                  key={name}
                  className="min-w-32 flex-1"
                  aria-label={t(`mqtt-property-${name}`)}
                  placeholder={t(`mqtt-property-${name}`)}
                  value={item.properties?.[name] ?? ""}
                  onChange={(e) => property(name, e.target.value || undefined)}
                />
              ))}
              <Input
                type="number"
                min={0}
                className="min-w-32 flex-1"
                aria-label={t("mqtt-property-messageExpirySecs")}
                placeholder={t("mqtt-property-messageExpirySecs")}
                value={item.properties?.messageExpirySecs ?? ""}
                onChange={(e) =>
                  property("messageExpirySecs", e.target.value ? Number(e.target.value) : undefined)
                }
              />
            </div>
            <KeyValueTable
              label={t("mqtt-property-user")}
              rows={item.properties?.user ?? []}
              onChange={(user) => property("user", user.length ? user : undefined)}
            />
          </div>
        </details>
      )}
      <div className="min-h-0 flex-1">
        <TemplateEditor
          key={saved.selected}
          collectionId={collectionId}
          path={path}
          label={t("realtime-message-content")}
          language={/^\s*[[{]/.test(item.payload ?? "") ? "json" : undefined}
          value={item.payload ?? ""}
          onChange={(payload) => patch({ payload })}
        />
      </div>
    </div>
  );
}

/** Abonnements demandés à la connexion ; connecté, chacun se prend et se quitte à la main. */
export function Subscriptions({ draft, edit, canSend, onSend }: ComposerProps) {
  const { t } = useApp().i18n;
  const rows = (readPath(draft, "subscriptions") ?? []) as { topic: string; qos?: number }[];
  const write = (next: typeof rows) => edit((d) => ({ ...d, subscriptions: next }));
  return (
    <div className="flex flex-col gap-2 p-3">
      <p className="text-fg-muted">{t("mqtt-subscriptions-hint")}</p>
      {rows.map((row, index) => {
        const patch = (change: Partial<typeof row>) =>
          write(rows.map((old, i) => (i === index ? { ...old, ...change } : old)));
        return (
          <div key={index} className="flex flex-wrap items-center gap-2">
            <Input
              className="min-w-32 flex-1 font-editor"
              aria-label={t("mqtt-filter")}
              placeholder={t("mqtt-filter")}
              value={row.topic}
              onChange={(e) => patch({ topic: e.target.value })}
            />
            <QosSelect value={row.qos} onChange={(qos) => patch({ qos })} />
            <Button
              disabled={!canSend || !row.topic}
              onClick={() => onSend({ kind: "subscribe", value: row })}
            >
              {t("mqtt-subscribe")}
            </Button>
            <Button
              disabled={!canSend || !row.topic}
              onClick={() => onSend({ kind: "unsubscribe", value: row.topic })}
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
      <Button className="self-start" onClick={() => write([...rows, { topic: "" }])}>
        <Icon name="action.new" />
        {t("mqtt-subscription-add")}
      </Button>
    </div>
  );
}
