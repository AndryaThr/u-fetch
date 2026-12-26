import { useState } from "react";
import { useApp } from "../context";
import { Icon } from "../icons";
import { KeyValueTable } from "../request/KeyValueTable";
import { TemplateEditor } from "../request/TemplateEditor";
import { Button } from "../ui/button";
import { Input, Select } from "../ui/field";
import type { EmitDraft, MessageDraft, Outgoing, RealtimeDraft } from "./model";

const TYPES = ["text", "json", "xml", "binary"] as const;
export const bar = "flex flex-wrap items-center gap-2 border-b border-border p-2";

export interface ComposerProps {
  collectionId: string;
  path: string;
  draft: RealtimeDraft;
  canSend: boolean;
  edit(change: (draft: RealtimeDraft) => RealtimeDraft): void;
  onSend(message: Outgoing): void;
}

/** Éléments enregistrés : en choisir un, l'envoyer à l'ouverture, le retirer. */
export function Saved({
  names,
  selected,
  atOpen,
  onSelect,
  onAtOpen,
  onAdd,
  onRemove,
}: {
  names: readonly string[];
  selected: number;
  atOpen: boolean;
  onSelect(index: number): void;
  /** Absent : ces éléments ne partent pas à l'ouverture. */
  onAtOpen?(value: boolean): void;
  onAdd(): void;
  onRemove(): void;
}) {
  const { t } = useApp().i18n;
  return (
    <>
      <Select
        aria-label={t("realtime-saved")}
        value={selected}
        onChange={(e) => onSelect(Number(e.target.value))}
      >
        {names.length === 0 && <option value={0}>{t("realtime-saved-empty")}</option>}
        {names.map((name, index) => (
          <option key={index} value={index}>
            {name || t("realtime-message-unnamed", { index: index + 1 })}
          </option>
        ))}
      </Select>
      <Button
        variant="ghost"
        size="icon"
        aria-label={t("realtime-message-add")}
        title={t("realtime-message-add")}
        onClick={onAdd}
      >
        <Icon name="action.new" />
      </Button>
      <Button
        variant="ghost"
        size="icon"
        aria-label={t("realtime-message-remove")}
        title={t("realtime-message-remove")}
        disabled={names.length === 0}
        onClick={onRemove}
      >
        <Icon name="action.delete" />
      </Button>
      {onAtOpen && (
        <label className="flex items-center gap-1.5">
          <input
            type="checkbox"
            disabled={!names[selected]}
            checked={atOpen}
            onChange={(e) => onAtOpen(e.target.checked)}
          />
          {t("realtime-send-on-open")}
        </label>
      )}
    </>
  );
}

/** Liste enregistrée (`messages:`, `emits:`, `publishes:` ou `calls:`) et élément choisi. */
export function useSaved<T extends { name?: string }>(
  { draft, edit }: ComposerProps,
  list: "messages" | "emits" | "publishes" | "calls",
  action: "message" | "emit",
  blank: T,
) {
  const [index, setIndex] = useState(0);
  const items = (draft[list] ?? []) as T[];
  const selected = Math.min(index, Math.max(0, items.length - 1));
  const item = items[selected] ?? blank;
  const actions = draft.onOpen ?? [];
  const setOnOpen = (d: RealtimeDraft, onOpen: RealtimeDraft["onOpen"]) => ({ ...d, onOpen });
  const patch = (change: Partial<T>) =>
    edit((d) => {
      const current = (d[list] ?? []) as T[];
      const next = { ...(current[selected] ?? blank), ...change };
      const renamed =
        change.name === undefined
          ? d.onOpen
          : d.onOpen?.map((a) => (a[action] === item.name ? { [action]: change.name } : a));
      const all = current.length ? current.map((old, i) => (i === selected ? next : old)) : [next];
      return { ...setOnOpen(d, renamed), [list]: all };
    });
  return {
    item,
    patch,
    bar: {
      names: items.map(({ name }) => name ?? ""),
      selected,
      atOpen: !!item.name && actions.some((a) => a[action] === item.name),
      onSelect: setIndex,
      onAtOpen: (value: boolean) =>
        edit((d) => {
          const others = (d.onOpen ?? []).filter((a) => a[action] !== item.name);
          return setOnOpen(d, value ? [...others, { [action]: item.name }] : others);
        }),
      onAdd: () => {
        setIndex(items.length);
        edit((d) => ({ ...d, [list]: [...((d[list] ?? []) as T[]), blank] }));
      },
      onRemove: () =>
        edit((d) => ({
          ...setOnOpen(
            d,
            d.onOpen?.filter((a) => !item.name || a[action] !== item.name),
          ),
          [list]: ((d[list] ?? []) as T[]).filter((_, i) => i !== selected),
        })),
    },
  };
}

/** Message WebSocket : type, contenu et envoi. */
export function MessageComposer(props: ComposerProps) {
  const { collectionId, path, draft, edit, canSend, onSend } = props;
  const { t } = useApp().i18n;
  const stomp = draft.stomp !== undefined;
  const {
    item,
    patch,
    bar: saved,
  } = useSaved<MessageDraft>(props, "messages", "message", {
    type: "text",
    content: "",
  });
  const type = item.type ?? "text";
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className={bar}>
        <Saved {...saved} />
        <label className="ml-auto flex items-center gap-1.5">
          <input
            type="checkbox"
            checked={stomp}
            onChange={(e) =>
              edit((d) => ({ ...d, stomp: e.target.checked ? { subscriptions: [] } : undefined }))
            }
          />
          {t("stomp-toggle")}
        </label>
      </div>
      {stomp && (
        <div className={bar}>
          <Input
            className="min-w-32 flex-1 font-editor"
            aria-label={t("stomp-destination")}
            placeholder={t("stomp-destination")}
            value={item.destination ?? ""}
            onChange={(e) => patch({ destination: e.target.value || undefined })}
          />
        </div>
      )}
      <div className={bar}>
        <Input
          className="w-40"
          aria-label={t("realtime-message-name")}
          placeholder={t("realtime-message-name")}
          value={item.name ?? ""}
          onChange={(e) => patch({ name: e.target.value || undefined })}
        />
        <Select
          aria-label={t("realtime-message-type")}
          value={type}
          onChange={(e) => patch({ type: e.target.value as MessageDraft["type"] })}
        >
          {TYPES.map((name) => (
            <option key={name} value={name}>
              {t(`realtime-type-${name}`)}
            </option>
          ))}
        </Select>
        {type === "binary" && (
          <Select
            aria-label={t("realtime-message-encoding")}
            value={item.encoding ?? "base64"}
            onChange={(e) => patch({ encoding: e.target.value as MessageDraft["encoding"] })}
          >
            <option value="base64">{"Base64"}</option>
            <option value="hex">{t("realtime-encoding-hex")}</option>
          </Select>
        )}
        <span className="flex-1" />
        {!stomp && (
          <Button disabled={!canSend} onClick={() => onSend({ kind: "ping" })}>
            {t("realtime-ping")}
          </Button>
        )}
        <Button
          variant="primary"
          disabled={!canSend || (stomp && !item.destination)}
          onClick={() => onSend({ kind: "message", value: item })}
        >
          <Icon name="action.send" />
          {t("realtime-send")}
        </Button>
      </div>
      {stomp && (
        <details key={saved.selected} className="shrink-0 border-b border-border p-2">
          <summary className="cursor-pointer">{t("stomp-headers")}</summary>
          <div className="max-h-64 overflow-auto pt-2">
            <KeyValueTable
              noun="header"
              label={t("stomp-headers")}
              rows={item.headers ?? []}
              onChange={(headers) => patch({ headers: headers.length ? headers : undefined })}
            />
          </div>
        </details>
      )}
      <div className="min-h-0 flex-1">
        <TemplateEditor
          // Un éditeur par message : l'historique d'annulation lui appartient.
          key={saved.selected}
          collectionId={collectionId}
          path={path}
          label={t("realtime-message-content")}
          language={type === "json" || type === "xml" ? type : undefined}
          value={item.content ?? ""}
          onChange={(content) => patch({ content })}
        />
      </div>
    </div>
  );
}

/** Émission Socket.IO : événement, arguments JSON et acquittement. */
export function EmitComposer(props: ComposerProps) {
  const { collectionId, path, canSend, onSend } = props;
  const { t } = useApp().i18n;
  const {
    item,
    patch,
    bar: saved,
  } = useSaved<EmitDraft>(props, "emits", "emit", {
    event: "message",
  });
  const [edited, setEdited] = useState<{ index: number; text: string }>();
  const text =
    edited?.index === saved.selected ? edited.text : JSON.stringify(item.args ?? [], null, 2);
  let args: unknown;
  try {
    args = JSON.parse(text);
  } catch {
    args = undefined;
  }
  const valid = Array.isArray(args);
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className={bar}>
        <Saved {...saved} />
      </div>
      <div className={bar}>
        <Input
          className="w-40"
          aria-label={t("realtime-message-name")}
          placeholder={t("realtime-message-name")}
          value={item.name ?? ""}
          onChange={(e) => patch({ name: e.target.value || undefined })}
        />
        <Input
          className="w-40"
          aria-label={t("realtime-event-name")}
          placeholder={t("realtime-event-name")}
          value={item.event}
          onChange={(e) => patch({ event: e.target.value })}
        />
        <label className="flex items-center gap-1.5">
          <input
            type="checkbox"
            checked={item.ack === true}
            onChange={(e) => patch({ ack: e.target.checked })}
          />
          {t("realtime-ack")}
        </label>
        <span className="flex-1" />
        <Button
          variant="primary"
          disabled={!canSend || !valid || !item.event}
          onClick={() => onSend({ kind: "emit", value: { ...item, args } })}
        >
          <Icon name="action.send" />
          {t("realtime-emit")}
        </Button>
      </div>
      {!valid && (
        <p role="alert" className="px-3 py-1 text-danger">
          {t("realtime-args-invalid")}
        </p>
      )}
      <div className="min-h-0 flex-1">
        <TemplateEditor
          key={saved.selected}
          collectionId={collectionId}
          path={path}
          label={t("realtime-args")}
          language="json"
          value={text}
          onChange={(next) => {
            setEdited({ index: saved.selected, text: next });
            try {
              const value = JSON.parse(next) as unknown;
              if (Array.isArray(value)) patch({ args: value });
            } catch {
              // JSON en cours de frappe : gardé à l'écran, pas dans le fichier.
            }
          }}
        />
      </div>
    </div>
  );
}
