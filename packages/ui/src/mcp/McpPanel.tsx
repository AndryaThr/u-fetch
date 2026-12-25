import { useEffect, useMemo, useRef } from "react";
import { useApp } from "../context";
import { jsonWith } from "../editor/jsonSchema";
import { Icon } from "../icons";
import { bar, Saved, useSaved, type ComposerProps } from "../realtime/Composer";
import type { LiveState } from "../realtime/live";
import type { McpCallDraft } from "../realtime/model";
import { KeyValueTable } from "../request/KeyValueTable";
import { TemplateEditor } from "../request/TemplateEditor";
import { fields, valueAt, type Field } from "../settings/settings";
import { Button } from "../ui/button";
import { Input, Select, Textarea } from "../ui/field";
import { catalogOf, listMessage, listsOf, type McpItem } from "./catalog";

const KINDS = ["tool", "resource", "prompt"] as const;
const BLANK: McpCallDraft = { name: "", kind: "tool", target: "" };

type Tree = Record<string, unknown>;

function parse(text: string | undefined): Tree | undefined {
  if (!text?.trim()) return {};
  try {
    const value: unknown = JSON.parse(text);
    return typeof value === "object" && value !== null && !Array.isArray(value)
      ? (value as Tree)
      : undefined;
  } catch {
    // Une variable sans guillemets (`{{n}}`) ne se lit pas : reste l'éditeur.
    return undefined;
  }
}

/** Copie où `path` vaut `value` ; `undefined` retire la clé, et l'objet devenu vide. */
function withValue(tree: Tree, [head = "", ...rest]: string[], value: unknown): Tree {
  const { [head]: old, ...others } = tree;
  const next = rest.length
    ? withValue(typeof old === "object" && old !== null ? (old as Tree) : {}, rest, value)
    : value;
  const empty = next === undefined || (rest.length > 0 && !Object.keys(next as Tree).length);
  return empty ? others : { ...tree, [head]: next };
}

/** Un argument simple ; les listes et les objets s'écrivent en JSON. */
function Argument({
  field,
  required,
  value,
  onChange,
}: {
  field: Field;
  required: boolean;
  value: unknown;
  onChange(value: unknown): void;
}) {
  const { path, kind, options } = field;
  const label = `${path}${required ? " *" : ""}`;
  if (kind === "boolean") {
    return (
      <label className="flex items-center gap-2">
        <input
          type="checkbox"
          checked={value === true}
          onChange={(e) => onChange(e.target.checked)}
        />
        {label}
      </label>
    );
  }
  const shown = value === undefined || value === null ? "" : String(value);
  const write = (text: string) => {
    if (text === "") onChange(undefined);
    // Une variable (`{{jours}}`) garde sa forme de texte.
    else if (kind === "integer" || kind === "number")
      onChange(text.trim() !== "" && String(Number(text)) === text ? Number(text) : text);
    else onChange(text);
  };
  return (
    <label className="flex items-center gap-2">
      <span className="w-40 shrink-0 truncate" title={label}>
        {label}
      </span>
      {kind === "enum" ? (
        <Select className="flex-1" value={shown} onChange={(e) => write(e.target.value)}>
          <option value="" />
          {shown && !options?.includes(shown) && <option value={shown}>{shown}</option>}
          {options?.map((option) => (
            <option key={option} value={option}>
              {option}
            </option>
          ))}
        </Select>
      ) : (
        <Input
          className="flex-1 font-editor"
          inputMode={kind === "string" ? undefined : "decimal"}
          value={shown}
          onChange={(e) => write(e.target.value)}
        />
      )}
    </label>
  );
}

/** Éléments du serveur, appels enregistrés et formulaire de l'appel choisi (plan 51). */
export function McpPanel({ state, ...props }: ComposerProps & { state: LiveState }) {
  const { collectionId, path, canSend, onSend } = props;
  const { t } = useApp().i18n;
  const {
    item: call,
    patch,
    bar: saved,
  } = useSaved<McpCallDraft>(props, "calls", "message", BLANK);
  const { handshake, events } = state;
  const catalog = useMemo(() => catalogOf(events), [events]);
  const lists = useMemo(() => listsOf(handshake?.body), [handshake?.body]);
  const sent = useRef(new Set<string>());

  // Ouvrir la connexion suffit à voir ce que le serveur propose, page après page.
  useEffect(() => {
    if (!canSend) {
      sent.current.clear();
      return;
    }
    const ask = (method: string, cursor?: string) => {
      const key = `${method} ${cursor ?? ""}`;
      if (sent.current.has(key)) return;
      sent.current.add(key);
      onSend(listMessage(method, cursor));
    };
    if (!catalog.asked) lists.forEach((method) => ask(method));
    catalog.next.forEach((cursor, method) => ask(method, cursor));
  }, [canSend, catalog, lists, onSend]);

  const known = catalog.items.find(
    ({ kind, target }) => kind === call.kind && target === call.target,
  );
  const values = parse(call.arguments);
  const form = useMemo(() => {
    // Un nom à point ne se distingue pas d'un objet imbriqué : à écrire en JSON.
    const dotted = Object.keys(known?.schema?.properties ?? {}).filter((name) =>
      name.includes("."),
    );
    return known?.schema
      ? fields(JSON.stringify(known.schema)).filter(
          ({ kind, path }) => kind !== "list" && !dotted.some((name) => path.startsWith(name)),
        )
      : [];
  }, [known]);
  const language = useMemo(() => (known?.schema ? jsonWith(known.schema) : "json"), [known]);

  const choose = (item: McpItem) =>
    patch({
      name: call.name || item.label,
      kind: item.kind,
      target: item.target,
      arguments: item.target === call.target ? call.arguments : undefined,
    });
  const refresh = () => {
    sent.current.clear();
    lists.forEach((method) => onSend(listMessage(method)));
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className={bar}>
        <Saved {...saved} onAtOpen={undefined} />
        <Input
          className="w-40"
          aria-label={t("realtime-message-name")}
          placeholder={t("realtime-message-name")}
          value={call.name}
          onChange={(e) => patch({ name: e.target.value })}
        />
        <Button className="ml-auto" disabled={!canSend || !lists.length} onClick={refresh}>
          {t("mcp-refresh")}
        </Button>
      </div>
      <div className="flex min-h-0 flex-1">
        <nav
          aria-label={t("mcp-catalog")}
          className="w-56 shrink-0 overflow-auto border-r border-border p-2"
        >
          {catalog.items.length === 0 && (
            <p className="text-fg-muted">
              {t(canSend ? "mcp-catalog-empty" : "mcp-catalog-closed")}
            </p>
          )}
          {KINDS.map((kind) => {
            const items = catalog.items.filter((item) => item.kind === kind);
            return items.length ? (
              <section key={kind} className="pb-2">
                <h2 className="font-semibold">{t(`mcp-kind-${kind}s`)}</h2>
                <ul>
                  {items.map((item) => (
                    <li key={item.target}>
                      <button
                        type="button"
                        className="w-full truncate rounded px-1 py-0.5 text-left hover:bg-hover aria-pressed:bg-selected"
                        aria-pressed={item === known}
                        title={item.description ?? item.target}
                        onClick={() => choose(item)}
                      >
                        {item.label}
                      </button>
                    </li>
                  ))}
                </ul>
              </section>
            ) : null;
          })}
        </nav>
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <div className={bar}>
            <Select
              aria-label={t("mcp-kind")}
              value={call.kind ?? "tool"}
              onChange={(e) => patch({ kind: e.target.value as McpCallDraft["kind"] })}
            >
              {KINDS.map((kind) => (
                <option key={kind} value={kind}>
                  {t(`mcp-kind-${kind}`)}
                </option>
              ))}
            </Select>
            <Input
              className="min-w-32 flex-1 font-editor"
              aria-label={t("mcp-target")}
              placeholder={t("mcp-target")}
              value={call.target}
              onChange={(e) => patch({ target: e.target.value })}
            />
            <Button
              variant="primary"
              disabled={!canSend || !call.target}
              onClick={() => onSend({ kind: "call", value: call })}
            >
              <Icon name="action.send" />
              {t("mcp-call")}
            </Button>
          </div>
          {known?.description && (
            <p
              tabIndex={0}
              className="max-h-24 shrink-0 overflow-auto border-b border-border p-2 whitespace-pre-wrap text-fg-muted"
            >
              {known.description}
            </p>
          )}
          {form.length > 0 && values && (
            <fieldset className="flex max-h-[50%] shrink-0 flex-col gap-2 overflow-auto border-b border-border p-2">
              <legend className="sr-only">{t("mcp-arguments")}</legend>
              {form.map((field) => (
                <Argument
                  key={field.path}
                  field={field}
                  required={!!known?.schema?.required?.includes(field.path)}
                  value={valueAt(values, field.path)}
                  onChange={(value) => {
                    const next = withValue(values, field.path.split("."), value);
                    patch({
                      arguments: Object.keys(next).length
                        ? JSON.stringify(next, null, 2)
                        : undefined,
                    });
                  }}
                />
              ))}
            </fieldset>
          )}
          {call.kind !== "resource" && (
            <div className="min-h-0 flex-1">
              <TemplateEditor
                key={`${saved.selected} ${call.target}`}
                collectionId={collectionId}
                path={path}
                label={t("mcp-arguments")}
                language={language}
                value={call.arguments ?? ""}
                onChange={(text) => patch({ arguments: text || undefined })}
              />
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

/** Processus d'un serveur stdio : un argument par ligne, et son environnement. */
export function McpProcess({ draft, edit }: Pick<ComposerProps, "draft" | "edit">) {
  const { t } = useApp().i18n;
  return (
    <div className="flex flex-col gap-3 p-3">
      <p className="text-fg-muted">{t("mcp-process-hint")}</p>
      <label className="flex flex-col gap-1">
        {t("mcp-args")}
        <Textarea
          className="font-editor"
          rows={4}
          defaultValue={(draft.args ?? []).join("\n")}
          onChange={(e) => {
            const args = e.target.value.split("\n").filter(Boolean);
            edit((d) => ({ ...d, args: args.length ? args : undefined }));
          }}
        />
      </label>
      <section className="flex flex-col gap-1">
        <h2>{t("mcp-env")}</h2>
        <KeyValueTable
          label={t("mcp-env")}
          rows={draft.env ?? []}
          onChange={(env) => edit((d) => ({ ...d, env: env.length ? env : undefined }))}
        />
      </section>
    </div>
  );
}
