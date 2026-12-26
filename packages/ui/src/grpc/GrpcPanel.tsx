import { useEffect, useEffectEvent, useMemo, useState } from "react";
import type { CoreError, GrpcMessage, GrpcService } from "../bindings";
import { useApp } from "../context";
import { jsonWith, type JsonSchema } from "../editor/jsonSchema";
import { Icon } from "../icons";
import type { LiveState, LiveStore } from "../realtime/live";
import type { GrpcDraft } from "../realtime/model";
import { TemplateEditor } from "../request/TemplateEditor";
import { Button } from "../ui/button";
import { Input, Select } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { PathField } from "../ui/path-field";
import { useTask } from "../ui/useTask";

const bar = "flex flex-wrap items-center gap-2 border-b border-border p-2";

/** Onglet Message d'un appel gRPC : schéma, méthode, message et flux (plan 47). */
export function GrpcPanel({
  collectionId,
  path,
  draft,
  edit,
  state,
  onSend,
}: {
  collectionId: string;
  path: string;
  draft: GrpcDraft;
  edit(change: (draft: GrpcDraft) => GrpcDraft): void;
  state: LiveState;
  onSend: LiveStore["send"];
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { busy, error, run } = useTask();
  const proto = draft.proto?.trim() ?? "";
  const { service, method, messages = [] } = draft;
  const [read, setRead] = useState<{
    proto: string;
    services: GrpcService[] | null;
    error?: CoreError;
  }>();
  const [known, setKnown] = useState<GrpcMessage | null>(null);
  const [index, setIndex] = useState(0);
  const [typedProto, setTypedProto] = useState<string>();
  const keepProto = (next: string) => {
    setTypedProto(undefined);
    if (next.trim() !== proto) patch({ proto: next.trim() || undefined });
  };

  const describe = useEffectEvent(() =>
    transport.grpcDescribe(collectionId, path, draft as never, false),
  );
  useEffect(() => {
    let live = true;
    describe()
      .then((services) => live && setRead({ proto, services }))
      .catch((error: CoreError) => live && setRead({ proto, services: null, error }));
    return () => {
      live = false;
    };
  }, [collectionId, path, proto]);
  const { services, error: unread } = read && read.proto === proto ? read : {};

  // Exemple et propositions de la méthode choisie ; une méthode inconnue n'en a pas.
  const ask = useEffectEvent(() => transport.grpcMessage(collectionId, path, draft as never));
  useEffect(() => {
    if (!services || !service || !method) return;
    let live = true;
    ask()
      .then((message) => live && setKnown(message))
      .catch(() => live && setKnown(null));
    return () => {
      live = false;
    };
  }, [services, service, method]);
  const methods = services?.find(({ name }) => name === service)?.methods;
  const described = methods?.find(({ name }) => name === method);
  const message = described ? known : null;
  const language = useMemo(
    () => (message ? jsonWith(message.schema as JsonSchema) : ("json" as const)),
    [message],
  );

  function patch(fields: Partial<GrpcDraft>) {
    edit((d) => ({ ...d, ...fields }));
  }
  const selected = Math.min(index, Math.max(0, messages.length - 1));
  const text = messages.length ? messages[selected]! : (draft.message ?? "");
  const write = (value: string) =>
    edit((d) =>
      d.messages?.length
        ? { ...d, messages: d.messages.map((old, i) => (i === selected ? value : old)) }
        : { ...d, message: value || undefined },
    );
  // Sans schéma, le mode n'est connu qu'une fois l'appel commencé.
  const protocol = state.handshake?.protocol;
  const streaming = described?.clientStreaming ?? (protocol === "client" || protocol === "bidi");
  const canSend = streaming && state.phase === "open" && !state.archived && !messages.length;
  const mode = described
    ? described.clientStreaming
      ? described.serverStreaming
        ? "bidi"
        : "client"
      : described.serverStreaming
        ? "server"
        : "unary"
    : undefined;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className={bar}>
        {/* Écrit à la sortie du champ : chaque lettre lancerait la lecture d'un fichier. */}
        <PathField
          className="min-w-32 flex-1"
          collectionId={collectionId}
          extensions={["proto"]}
          aria-label={t("grpc-proto")}
          title={t("grpc-proto")}
          placeholder={t("grpc-proto-placeholder")}
          value={typedProto ?? proto}
          onChange={(next, picked) => {
            setTypedProto(next);
            if (picked) keepProto(next);
          }}
          onBlur={() => typedProto !== undefined && keepProto(typedProto)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.ctrlKey) e.currentTarget.blur();
          }}
        />
        {!proto && (
          <>
            <Button
              disabled={busy || !draft.url.trim()}
              title={t("grpc-reflect-hint")}
              onClick={() =>
                void run(async () => {
                  const services = await transport.grpcDescribe(
                    collectionId,
                    path,
                    draft as never,
                    true,
                  );
                  setRead({ proto: "", services });
                })
              }
            >
              {t("grpc-reflect")}
            </Button>
            <Button
              disabled={busy || !services}
              title={t("grpc-save-schema-hint")}
              onClick={() =>
                void run(async () =>
                  patch({
                    proto: await transport.grpcSaveSchema(collectionId, path, draft as never),
                  }),
                )
              }
            >
              {t("grpc-save-schema")}
            </Button>
          </>
        )}
      </div>
      <div className={bar}>
        {services ? (
          <Select
            className="min-w-32 flex-1"
            aria-label={t("grpc-service")}
            value={service}
            onChange={(e) => patch({ service: e.target.value, method: "" })}
          >
            {!services.some(({ name }) => name === service) && (
              <option value={service}>{service || t("grpc-choose")}</option>
            )}
            {services.map(({ name }) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </Select>
        ) : (
          <Input
            className="min-w-32 flex-1"
            aria-label={t("grpc-service")}
            placeholder={t("grpc-service")}
            value={service}
            onChange={(e) => patch({ service: e.target.value })}
          />
        )}
        {methods ? (
          <Select
            className="min-w-32 flex-1"
            aria-label={t("grpc-method")}
            title={described?.doc ?? undefined}
            value={method}
            onChange={(e) => patch({ method: e.target.value })}
          >
            {!described && <option value={method}>{method || t("grpc-choose")}</option>}
            {methods.map(({ name }) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </Select>
        ) : (
          <Input
            className="min-w-32 flex-1"
            aria-label={t("grpc-method")}
            placeholder={t("grpc-method")}
            value={method}
            onChange={(e) => patch({ method: e.target.value })}
          />
        )}
        <Button
          disabled={!message}
          title={t("grpc-sample-hint")}
          onClick={() => message && write(message.sample)}
        >
          {t("grpc-sample")}
        </Button>
        {mode && <p className="w-full text-fg-muted">{t(`grpc-mode-${mode}`)}</p>}
        <ErrorText error={[unread, error]} />
      </div>
      {(streaming || messages.length > 0) && (
        <div className={bar}>
          <Select
            aria-label={t("grpc-messages")}
            value={selected}
            onChange={(e) => setIndex(Number(e.target.value))}
          >
            {messages.length === 0 && <option value={0}>{t("grpc-messages-none")}</option>}
            {messages.map((_, i) => (
              <option key={i} value={i}>
                {t("realtime-message-unnamed", { index: i + 1 })}
              </option>
            ))}
          </Select>
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("realtime-message-add")}
            title={t("realtime-message-add")}
            onClick={() => {
              setIndex(messages.length);
              // Le premier message gardé reprend celui en cours d'écriture.
              patch({ messages: messages.length ? [...messages, ""] : [draft.message ?? ""] });
            }}
          >
            <Icon name="action.new" />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("realtime-message-remove")}
            title={t("realtime-message-remove")}
            disabled={messages.length === 0}
            onClick={() => patch({ messages: messages.filter((_, i) => i !== selected) })}
          >
            <Icon name="action.delete" />
          </Button>
          <span className="min-w-0 flex-1 text-fg-muted">
            {t(messages.length ? "grpc-messages-hint" : "grpc-interactive-hint")}
          </span>
          <Button disabled={!canSend} onClick={() => onSend({ kind: "end" })}>
            {t("grpc-end")}
          </Button>
          <Button
            variant="primary"
            disabled={!canSend}
            onClick={() => onSend({ kind: "message", value: { type: "json", content: text } })}
          >
            <Icon name="action.send" />
            {t("realtime-send")}
          </Button>
        </div>
      )}
      <div className="min-h-0 flex-1">
        <TemplateEditor
          key={selected}
          collectionId={collectionId}
          path={path}
          label={t("realtime-message-content")}
          language={language}
          value={text}
          onChange={write}
        />
      </div>
    </div>
  );
}
