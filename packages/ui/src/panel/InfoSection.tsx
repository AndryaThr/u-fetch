import { useCallback, useMemo } from "react";
import type { Diagnostic, IndexEntry } from "../bindings";
import { useApp } from "../context";
import { fieldLabel } from "../git/Changes";
import { Icon } from "../icons";
import type { AnyRequestDraft } from "../request/model";
import { useItemDraft } from "../request/useRequest";
import { FolderDescription } from "../richtext/FolderDescription";
import { RichText } from "../richtext/RichText";
import { isRequestKind } from "../tree/TreePane";
import { ErrorText } from "../ui/notice";
import { tokensOf } from "../variables/lookup";
import { useVariables } from "../variables/scope";
import { Block } from "./Block";
import { useAnswer, useRevision, useSettled } from "./hooks";
import { TemplateText } from "../variables/TemplateText";

/** Ce qui entoure un élément : description, adresse, héritage, variables, usages. */
export function InfoSection({
  collectionId,
  entry,
}: {
  collectionId: string;
  /** Absent : la collection. */
  entry?: IndexEntry;
}) {
  if (!entry || entry.kind === "folder")
    return (
      <>
        <FolderInfo key={entry?.path ?? ""} collectionId={collectionId} entry={entry} />
        {entry && <UsedBy collectionId={collectionId} path={entry.path} />}
      </>
    );
  return (
    <>
      <ItemInfo key={entry.id} collectionId={collectionId} entry={entry} />
      <UsedBy collectionId={collectionId} path={entry.path} />
    </>
  );
}

function FolderInfo({ collectionId, entry }: { collectionId: string; entry?: IndexEntry }) {
  const { t } = useApp().i18n;
  return (
    <Block title={t("description-title")}>
      <FolderDescription collectionId={collectionId} path={entry?.path ?? null} />
    </Block>
  );
}

interface Described {
  docs?: string;
}

function ItemInfo({ collectionId, entry }: { collectionId: string; entry: IndexEntry }) {
  const { t } = useApp().i18n;
  const { draft, edit, loadError, saveError } = useItemDraft<Described>(collectionId, entry.id);
  return (
    <>
      <ErrorText error={[loadError, saveError]} className="p-3" />
      {draft && isRequestKind(entry.kind) && (
        <RequestInfo
          collectionId={collectionId}
          path={entry.path}
          draft={draft as AnyRequestDraft}
        />
      )}
      {draft && entry.kind !== "example" && (
        <Block title={t("description-title")}>
          <RichText
            label={t("description-title")}
            add={t("description-add")}
            collectionId={collectionId}
            value={draft.docs ?? ""}
            onChange={(docs) =>
              edit((item) => {
                const next = { ...item, docs };
                if (!docs.trim()) delete (next as Described).docs;
                return next;
              })
            }
          />
        </Block>
      )}
    </>
  );
}

function RequestInfo({
  collectionId,
  path,
  draft,
}: {
  collectionId: string;
  path: string;
  draft: AnyRequestDraft;
}) {
  const { i18n, transport, navigation, trees } = useApp();
  const { t } = i18n;
  const settled = useSettled(draft, 300);
  const revision = useRevision(collectionId);
  const { value: context, error } = useAnswer(
    useCallback(
      () => transport.itemContext(collectionId, path, settled),
      // La révision relance la question : un dossier parent a pu changer.
      // oxlint-disable-next-line react-hooks/exhaustive-deps
      [transport, collectionId, path, settled, revision],
    ),
  );
  const text = useMemo(() => {
    const { docs: _, ...sent } = settled as unknown as Record<string, unknown>;
    return JSON.stringify(sent);
  }, [settled]);
  const variables = useVariables(collectionId, path, text);
  const names = [...new Set(tokensOf(text).map((token) => token.name))].sort();

  const remarkText = ({ code, args }: Diagnostic) =>
    t(`lint-${code}`, { ...args, field: fieldLabel(i18n, args.field ?? "url") });
  const originName = (origin: { path?: string | null; name?: string | null }) =>
    origin.name ?? t(origin.path ? "panel-origin-collection" : "panel-origin-settings");
  const showOrigin = (origin: { path?: string | null }) => {
    const folder = trees
      .get(collectionId)
      .entries()
      .find((entry) => entry.path === origin.path);
    return folder && (() => navigation.inspect(collectionId, folder.id));
  };
  const originLabel = (origin: { path?: string | null; name?: string | null }) => {
    const show = showOrigin(origin);
    const label = t("panel-inherited", { name: originName(origin) });
    return show ? (
      <button type="button" className="cursor-pointer text-accent underline" onClick={show}>
        {label}
      </button>
    ) : (
      <span className="text-fg-muted">{label}</span>
    );
  };

  return (
    <>
      <ErrorText error={error} className="p-3" />
      {context && context.remarks.length > 0 && (
        <Block title={t("panel-remarks")}>
          <ul className="flex flex-col gap-1">
            {context.remarks.map((remark, index) => (
              <li key={index}>
                <button
                  type="button"
                  className="flex w-full cursor-pointer items-start gap-1.5 rounded-sm p-1 text-left hover:bg-bg-hover"
                  onClick={() =>
                    navigation.goToField(collectionId, {
                      itemId: draft.id,
                      field: remark.args.field ?? "url",
                      text: remark.code.startsWith("var") ? remark.args.name : undefined,
                    })
                  }
                >
                  <Icon name="status.error" className="mt-0.5 text-warning" />
                  <span className="min-w-0 break-words">{remarkText(remark)}</span>
                </button>
              </li>
            ))}
          </ul>
        </Block>
      )}
      {context && (
        <>
          <Block title={t("panel-address")}>
            <p data-zone="output" className="font-output break-all select-text">
              {context.address || t("panel-none")}
            </p>
          </Block>
          <Block title={t("request-tab-auth")}>
            <p className="flex flex-wrap gap-x-2">
              <span>{t(`auth-type-${context.auth.kind}`)}</span>
              {context.auth.origin && originLabel(context.auth.origin)}
            </p>
          </Block>
          {context.headers.length > 0 && (
            <Block title={t("panel-headers")}>
              <ul className="flex flex-col gap-1.5">
                {context.headers.map((header) => (
                  <li key={header.name}>
                    <p className="break-all select-text">
                      {header.name}
                      <span className="text-fg-muted">
                        {": "}
                        <TemplateText text={header.value} />
                      </span>
                    </p>
                    {originLabel(header.origin)}
                  </li>
                ))}
              </ul>
            </Block>
          )}
        </>
      )}
      {names.length > 0 && (
        <Block title={t("panel-variables")}>
          <ul className="flex flex-col gap-1">
            {names.map((name) => {
              const ref = variables.refs.get(name);
              const { state } = variables.describe(name);
              const edit = variables.edit(name);
              const value = (
                <>
                  <span className="shrink-0 font-semibold">{name}</span>
                  <span
                    className={
                      state === "undefined"
                        ? "min-w-0 text-danger"
                        : "min-w-0 truncate text-fg-muted"
                    }
                  >
                    {state === "undefined"
                      ? t("panel-variable-undefined")
                      : state === "dynamic"
                        ? t("panel-variable-dynamic")
                        : ref?.value}
                  </span>
                </>
              );
              return (
                <li key={name}>
                  {edit ? (
                    <button
                      type="button"
                      className="flex w-full cursor-pointer gap-2 rounded-sm p-1 text-left hover:bg-bg-hover"
                      title={variables.describe(name).text}
                      onClick={edit}
                    >
                      {value}
                    </button>
                  ) : (
                    <p className="flex gap-2 p-1">{value}</p>
                  )}
                </li>
              );
            })}
          </ul>
        </Block>
      )}
    </>
  );
}

/** Automatisations, tests de charge, scripts et descriptions qui citent l'élément. */
function UsedBy({ collectionId, path }: { collectionId: string; path: string }) {
  const { i18n, transport, navigation } = useApp();
  const { t } = i18n;
  const revision = useRevision(collectionId);
  const { value: usages, error } = useAnswer(
    useCallback(
      () => transport.itemUsages(collectionId, path),
      // oxlint-disable-next-line react-hooks/exhaustive-deps
      [transport, collectionId, path, revision],
    ),
  );
  return (
    <Block title={t("panel-used-by")}>
      <ErrorText error={error} />
      {usages?.length === 0 && <p className="text-fg-muted">{t("panel-used-by-none")}</p>}
      <ul className="flex flex-col gap-1">
        {usages?.map(({ id, kind, name, path }) => (
          <li key={path}>
            {id ? (
              <button
                type="button"
                className="cursor-pointer text-left text-accent underline"
                title={path}
                onClick={() =>
                  kind === "folder"
                    ? navigation.inspect(collectionId, id)
                    : navigation.openItem(collectionId, id)
                }
              >
                {name ?? path}
              </button>
            ) : (
              <span title={path}>{name ?? path}</span>
            )}
          </li>
        ))}
      </ul>
    </Block>
  );
}
