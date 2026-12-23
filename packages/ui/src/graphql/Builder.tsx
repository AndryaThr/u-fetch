import {
  getNamedType,
  isAbstractType,
  isInterfaceType,
  isObjectType,
  type GraphQLArgument,
  type GraphQLNamedType,
  type GraphQLSchema,
} from "graphql";
import { useEffect, useMemo, useState } from "react";
import type { CoreError, GraphqlEdit, GraphqlSelection } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Input, Select } from "../ui/field";
import { ErrorText } from "../ui/notice";

const KINDS = ["query", "mutation", "subscription"] as const;
type Kind = (typeof KINDS)[number];
const idOf = (path: readonly string[]) => path.join("\n");

interface Node {
  /** Étape du chemin : nom du champ, ou `... on Type`. */
  step: string;
  type: GraphQLNamedType;
  args: readonly GraphQLArgument[];
}

/** Ce qui peut être coché sous `type` : ses champs, puis un fragment par type possible. */
function nodesOf(schema: GraphQLSchema, type: GraphQLNamedType): Node[] {
  const fields: Node[] =
    isObjectType(type) || isInterfaceType(type)
      ? Object.values(type.getFields()).map((field) => ({
          step: field.name,
          type: getNamedType(field.type),
          args: field.args,
        }))
      : [];
  const fragments = isAbstractType(type)
    ? schema.getPossibleTypes(type).map((possible) => ({
        step: `... on ${possible.name}`,
        type: possible,
        args: [],
      }))
    : [];
  return [...fields, ...fragments];
}

/**
 * Constructeur visuel (plan 45). Le texte de la requête reste la seule source : le
 * cœur en lit les champs cochés, et le modifie à chaque case.
 */
export function Builder({
  sdl,
  schema,
  query,
  operation,
  onChange,
}: {
  sdl: string;
  schema: GraphQLSchema;
  query: string;
  operation?: string;
  onChange(query: string): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [read, setRead] = useState<{ query: string; found: GraphqlSelection | null }>();
  const [chosen, setChosen] = useState<Kind>();
  const [opened, setOpened] = useState<ReadonlySet<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<CoreError>();

  useEffect(() => {
    let live = true;
    transport.graphqlSelection(query, operation ?? null).then(
      (found) => live && setRead({ query, found }),
      () => live && setRead({ query, found: null }),
    );
    return () => {
      live = false;
    };
  }, [transport, query, operation]);

  const found = read?.found;
  const kind = chosen ?? (found?.kind as Kind | undefined) ?? "query";
  const selected = useMemo(
    () =>
      new Map(
        (found?.kind === kind ? found.fields : []).map((field) => [
          idOf(field.path),
          new Map(field.arguments),
        ]),
      ),
    [found, kind],
  );
  // Un texte en cours de frappe : cocher effacerait ce que l'on écrit.
  const broken = read !== undefined && read.query.trim() !== "" && !found;
  const disabled = busy || broken || read?.query !== query;

  const apply = (edit: Omit<GraphqlEdit, "kind">) => {
    setBusy(true);
    setError(undefined);
    transport
      .graphqlEdit(sdl, query, operation ?? null, { kind, ...edit })
      .then(onChange)
      .catch(setError)
      .finally(() => setBusy(false));
  };
  const toggle = (id: string) =>
    setOpened((before) => {
      const next = new Set(before);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const roots = {
    query: schema.getQueryType(),
    mutation: schema.getMutationType(),
    subscription: schema.getSubscriptionType(),
  };
  const root = roots[kind];

  const level = (type: GraphQLNamedType, parent: readonly string[]) => (
    <ul className={parent.length ? "ml-5" : ""}>
      {nodesOf(schema, type).map((node) => {
        const path = [...parent, node.step];
        const id = idOf(path);
        const args = selected.get(id);
        const expandable = nodesOf(schema, node.type).length > 0;
        const open = opened.has(id);
        return (
          <li key={node.step}>
            <div className="flex items-center gap-1">
              {expandable ? (
                <button
                  type="button"
                  className="flex size-5 cursor-pointer items-center justify-center rounded-sm text-fg-muted hover:text-fg"
                  aria-expanded={open}
                  aria-label={t("graphql-builder-expand", { name: node.step })}
                  onClick={() => toggle(id)}
                >
                  <Icon name={open ? "tree.collapse" : "tree.expand"} />
                </button>
              ) : (
                <span className="size-5" />
              )}
              <label className="flex cursor-pointer items-center gap-2 font-editor">
                <input
                  type="checkbox"
                  checked={args !== undefined}
                  disabled={disabled}
                  onChange={(e) => apply({ path, on: e.target.checked })}
                />
                {node.step}
              </label>
            </div>
            {args && node.args.length > 0 && (
              <ul className="ml-10">
                {node.args.map((arg) => (
                  <li key={arg.name}>
                    <Argument
                      // Le texte modifié à la main remplace la valeur affichée.
                      key={args.get(arg.name) ?? ""}
                      name={`${node.step}.${arg.name}`}
                      label={arg.name}
                      type={String(arg.type)}
                      value={args.get(arg.name)}
                      disabled={disabled}
                      onChange={(on, value) => apply({ path, argument: arg.name, value, on })}
                    />
                  </li>
                ))}
              </ul>
            )}
            {open && level(node.type, path)}
          </li>
        );
      })}
    </ul>
  );

  return (
    <div className="flex flex-col gap-2 p-3">
      <Select
        aria-label={t("graphql-builder-kind")}
        value={kind}
        onChange={(e) => setChosen(e.target.value as Kind)}
      >
        {KINDS.filter((name) => roots[name]).map((name) => (
          <option key={name} value={name}>
            {name}
          </option>
        ))}
      </Select>
      {broken && (
        <p role="status" className="text-warning">
          {t("graphql-builder-broken")}
        </p>
      )}
      <ErrorText error={error} />
      {root && level(root, [])}
    </div>
  );
}

function Argument({
  name,
  label,
  type,
  value,
  disabled,
  onChange,
}: {
  name: string;
  label: string;
  type: string;
  value?: string;
  disabled: boolean;
  onChange(on: boolean, value?: string): void;
}) {
  const { t } = useApp().i18n;
  const commit = (text: string) => {
    if (text.trim() && text !== value) onChange(true, text);
  };
  return (
    <div className="flex items-center gap-2 py-0.5 font-editor">
      <label className="flex cursor-pointer items-center gap-2" title={type}>
        <input
          type="checkbox"
          checked={value !== undefined}
          disabled={disabled}
          onChange={(e) => onChange(e.target.checked)}
        />
        {label}
      </label>
      {value !== undefined && (
        <Input
          className="min-w-20 flex-1"
          aria-label={t("graphql-builder-value", { name })}
          defaultValue={value}
          disabled={disabled}
          onBlur={(e) => commit(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.ctrlKey) commit(e.currentTarget.value);
          }}
        />
      )}
    </div>
  );
}
