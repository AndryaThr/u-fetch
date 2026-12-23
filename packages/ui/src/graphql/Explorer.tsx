import {
  getNamedType,
  isAbstractType,
  isEnumType,
  isInputObjectType,
  isInterfaceType,
  isObjectType,
  type GraphQLArgument,
  type GraphQLField,
  type GraphQLInputField,
  type GraphQLNamedType,
  type GraphQLSchema,
  type GraphQLType,
} from "graphql";
import { useMemo, useState, type ReactNode } from "react";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Input } from "../ui/field";

const MAX_RESULTS = 200;
const link = "cursor-pointer text-accent hover:underline";

type AnyField = GraphQLField<unknown, unknown> | GraphQLInputField;

const fieldsOf = (type: GraphQLNamedType): AnyField[] =>
  isObjectType(type) || isInterfaceType(type) || isInputObjectType(type)
    ? Object.values(type.getFields() as Record<string, AnyField>)
    : [];

/** Explorateur du schéma : recherche, documentation, implémentations et unions. */
export function Explorer({ schema }: { schema: GraphQLSchema }) {
  const { t } = useApp().i18n;
  const [search, setSearch] = useState("");
  const [visited, setVisited] = useState<readonly string[]>([]);
  const types = useMemo(() => {
    const roots = [schema.getQueryType(), schema.getMutationType(), schema.getSubscriptionType()];
    const known = roots.filter((type) => !!type) as GraphQLNamedType[];
    const others = Object.values(schema.getTypeMap())
      .filter((type) => !type.name.startsWith("__") && !known.includes(type))
      .sort((a, b) => a.name.localeCompare(b.name));
    return [...known, ...others];
  }, [schema]);
  const wanted = search.trim().toLowerCase();
  const found = useMemo(() => {
    if (!wanted) return types.map((type) => ({ type, field: "" }));
    return types.flatMap((type) => [
      ...(type.name.toLowerCase().includes(wanted) ? [{ type, field: "" }] : []),
      ...fieldsOf(type)
        .filter((field) => field.name.toLowerCase().includes(wanted))
        .map((field) => ({ type, field: field.name })),
    ]);
  }, [types, wanted]);

  const open = (name: string) => {
    setSearch("");
    setVisited((before) => [...before, name]);
  };
  // Un schéma rechargé peut ne plus avoir ce type.
  const current = wanted ? undefined : schema.getType(visited.at(-1) ?? "");
  const typeLink = (type: GraphQLType) => (
    <button type="button" className={link} onClick={() => open(getNamedType(type).name)}>
      {String(type)}
    </button>
  );

  return (
    <div className="flex flex-col gap-2 p-3">
      <div className="flex gap-2">
        {current && (
          <Button onClick={() => setVisited((before) => before.slice(0, -1))}>
            {t("graphql-explorer-back")}
          </Button>
        )}
        <Input
          type="search"
          className="flex-1"
          aria-label={t("graphql-explorer-search")}
          placeholder={t("graphql-explorer-search")}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
      </div>
      {current ? (
        <TypeDetails schema={schema} type={current} typeLink={typeLink} />
      ) : (
        <ul aria-label={t("graphql-explorer-types")}>
          {found.slice(0, MAX_RESULTS).map(({ type, field }) => (
            <li key={`${type.name}.${field}`}>
              <button type="button" className={link} onClick={() => open(type.name)}>
                {field ? `${type.name}.${field}` : type.name}
              </button>
            </li>
          ))}
          {found.length > MAX_RESULTS && (
            <li className="text-fg-muted">
              {t("graphql-explorer-more", { count: found.length - MAX_RESULTS })}
            </li>
          )}
          {found.length === 0 && <li className="text-fg-muted">{t("graphql-explorer-empty")}</li>}
        </ul>
      )}
    </div>
  );
}

function TypeDetails({
  schema,
  type,
  typeLink,
}: {
  schema: GraphQLSchema;
  type: GraphQLNamedType;
  typeLink(type: GraphQLType): ReactNode;
}) {
  const { t } = useApp().i18n;
  const list = (label: string, types: readonly GraphQLNamedType[]) =>
    types.length > 0 && (
      <section>
        <h3 className="font-semibold">{t(label)}</h3>
        <ul>
          {types.map((other) => (
            <li key={other.name}>{typeLink(other)}</li>
          ))}
        </ul>
      </section>
    );
  const fields = fieldsOf(type);
  return (
    <article className="flex flex-col gap-3 select-text">
      <h2 className="font-editor font-semibold">{type.name}</h2>
      {type.description && <p>{type.description}</p>}
      {(isObjectType(type) || isInterfaceType(type)) &&
        list("graphql-explorer-implements", type.getInterfaces())}
      {isAbstractType(type) && list("graphql-explorer-possible", schema.getPossibleTypes(type))}
      {fields.length > 0 && (
        <section>
          <h3 className="font-semibold">{t("graphql-explorer-fields")}</h3>
          <ul className="flex flex-col gap-1">
            {fields.map((field) => (
              <li key={field.name}>
                <div className="font-editor">
                  {field.name}
                  <Arguments
                    args={"args" in field ? (field.args as readonly GraphQLArgument[]) : []}
                    typeLink={typeLink}
                  />
                  {": "}
                  {typeLink(field.type)}
                </div>
                <Notes description={field.description} deprecated={field.deprecationReason} />
              </li>
            ))}
          </ul>
        </section>
      )}
      {isEnumType(type) && (
        <section>
          <h3 className="font-semibold">{t("graphql-explorer-values")}</h3>
          <ul>
            {type.getValues().map((value) => (
              <li key={value.name}>
                <span className="font-editor">{value.name}</span>
                <Notes description={value.description} deprecated={value.deprecationReason} />
              </li>
            ))}
          </ul>
        </section>
      )}
    </article>
  );
}

function Arguments({
  args,
  typeLink,
}: {
  args: readonly GraphQLArgument[];
  typeLink(type: GraphQLType): ReactNode;
}) {
  if (args.length === 0) return null;
  return (
    <>
      {"("}
      {args.map((arg, index) => (
        <span key={arg.name} title={arg.description ?? undefined}>
          {index > 0 && ", "}
          {arg.name}
          {": "}
          {typeLink(arg.type)}
        </span>
      ))}
      {")"}
    </>
  );
}

function Notes({
  description,
  deprecated,
}: {
  description?: string | null;
  deprecated?: string | null;
}) {
  const { t } = useApp().i18n;
  return (
    <>
      {description && <p className="text-fg-muted">{description}</p>}
      {deprecated && (
        <p className="text-warning">{t("graphql-explorer-deprecated", { reason: deprecated })}</p>
      )}
    </>
  );
}
