import { useEffect, useRef, useState, type ClipboardEvent, type ReactNode } from "react";
import type { CoreError, ImplicitHeader } from "../bindings";
import { ScriptsTab, SettingsTab } from "../advanced";
import { useApp } from "../context";
import { useEssential } from "../essential";
import { Icon } from "../icons";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Menu, MenuItem } from "../ui/menu";
import { methodColor } from "../ui/method";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import { AuthTab } from "./AuthTab";
import { BodyTab } from "./BodyTab";
import { TemplateInput } from "../variables/TemplateInput";
import { KeyValueTable } from "./KeyValueTable";
import {
  COMMON_HEADERS,
  COMMON_METHODS,
  isGraphql,
  isLlm,
  isRequest,
  isSoap,
  type AnyRequestDraft,
  type RequestDraft,
  withDocs,
} from "./model";
import { RichText } from "../richtext/RichText";
import { useRevealField } from "./useRevealField";
import { fullUrl, listedParams, paramsFromUrl, syncPathParams, urlWithParams } from "./url";
import { TemplateText } from "../variables/TemplateText";

type Edit = (change: (draft: AnyRequestDraft) => AnyRequestDraft) => void;
type TabName = "params" | "auth" | "headers" | "body" | "scripts" | "settings" | "docs";
const ignore = () => {};

const tabsOf = (draft: AnyRequestDraft): readonly TabName[] => {
  if (isLlm(draft)) return ["body", "auth", "headers", "settings", "docs"];
  if (isSoap(draft) || isGraphql(draft))
    return ["body", "auth", "headers", "scripts", "settings", "docs"];
  return ["params", "auth", "headers", "body", "scripts", "settings", "docs"];
};

/** Lignes actives et nommées, pour le compteur des onglets. */
const count = (rows: { name: string; enabled?: boolean }[] | undefined) =>
  rows?.filter((row) => row.enabled !== false && row.name !== "").length ?? 0;

/** Méthode et URL ; une commande cURL collée remplit toute la requête. */
export function RequestBar({
  draft,
  edit,
  onError,
  onBlame,
}: {
  draft: AnyRequestDraft;
  edit: Edit;
  onError(error: CoreError | undefined): void;
  /** Historique d'un champ ; `url` pour la barre d'URL. */
  onBlame?(path: string): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const http = isRequest(draft) ? draft : undefined;
  const editHttp = (change: (d: RequestDraft) => RequestDraft) =>
    edit((d) => (isRequest(d) ? change(d) : d));
  const setUrl = (url: string) =>
    edit((d) =>
      isRequest(d)
        ? {
            ...d,
            url,
            params: paramsFromUrl(url, listedParams(d.url, d.params)),
            pathParams: syncPathParams(url, d.pathParams),
          }
        : isLlm(d)
          ? { ...d, url: url || undefined }
          : { ...d, url },
    );
  // Commande cURL collée dans la barre d'URL : la requête est remplie (plan 22).
  const onPaste = (e: ClipboardEvent) => {
    const text = e.clipboardData.getData("text/plain");
    if (!isRequest(draft) || !/^\s*curl(\.exe)?\s/.test(text)) return;
    e.preventDefault();
    onError(undefined);
    transport
      .curlToRequest(text)
      .then((value) => {
        const { method, url, headers, body } = value as RequestDraft;
        editHttp((d) => ({
          ...d,
          method,
          url,
          params: paramsFromUrl(url),
          pathParams: syncPathParams(url),
          headers: headers ?? [],
          body,
        }));
      })
      .catch((reason: CoreError) => onError(reason));
  };
  // SOAP, GraphQL et LLM : la méthode découle du transport, elle ne s'édite pas.
  const fixedMethod = isGraphql(draft) && draft.transport === "get" ? "GET" : "POST";

  return (
    <div className="flex h-9 min-w-0 flex-1 items-center rounded-md border border-border focus-within:border-focus">
      {http ? (
        <input
          className={cn(
            "h-full w-20 rounded-l-md bg-transparent pl-3 font-bold outline-none focus-visible:bg-bg-hover",
            methodColor(http.method),
          )}
          aria-label={t("request-method")}
          spellCheck={false}
          autoComplete="off"
          value={http.method}
          onChange={(e) => editHttp((d) => ({ ...d, method: e.target.value }))}
        />
      ) : (
        <span className={cn("w-24 px-3 font-bold", methodColor(fixedMethod))}>{fixedMethod}</span>
      )}
      {http && (
        <Menu
          trigger={
            <button
              type="button"
              className="mr-1 inline-flex size-6 cursor-pointer items-center justify-center rounded-sm text-fg-muted hover:bg-bg-hover hover:text-fg"
              aria-label={t("request-method-choose")}
              title={t("request-method-choose")}
            >
              <Icon name="tree.expand" className="size-3.5 rotate-90" />
            </button>
          }
        >
          {COMMON_METHODS.map((method) => (
            <MenuItem
              key={method}
              className={cn("font-bold", methodColor(method))}
              onSelect={() => editHttp((d) => ({ ...d, method }))}
            >
              {method}
            </MenuItem>
          ))}
        </Menu>
      )}
      <span className="h-5 w-px bg-border" />
      <TemplateInput
        data-address
        className="h-full min-w-0 flex-1 rounded-r-md font-editor"
        inputClassName="px-3 outline-none placeholder:text-fg-muted"
        aria-label={t("request-url")}
        placeholder={t(isLlm(draft) ? "llm-url-placeholder" : "request-url-placeholder")}
        spellCheck={false}
        autoComplete="off"
        value={http ? fullUrl(http.url, http.params) : (draft.url ?? "")}
        onChange={(e) => setUrl(e.target.value)}
        onPaste={onPaste}
      />
      {onBlame && (
        <Button
          variant="ghost"
          size="icon"
          className="mr-1"
          aria-label={t("git-blame-field")}
          title={t("git-blame-field")}
          onClick={() => onBlame("url")}
        >
          <Icon name="app.history" />
        </Button>
      )}
    </div>
  );
}

/** Onglet ajouté par l'écran qui réutilise l'éditeur. */
export interface ExtraTab {
  name: string;
  label: ReactNode;
  content: ReactNode;
}

/** Onglets d'une requête, sans son URL ni sa réponse. */
export function RequestTabs({
  collectionId,
  path,
  draft,
  edit,
  answeredId,
  extra = [],
  onBlame,
}: {
  collectionId: string;
  path: string;
  draft: AnyRequestDraft;
  edit: Edit;
  /** Dernier envoi terminé. */
  answeredId?: number;
  /** Onglets placés avant ceux de la requête. */
  extra?: readonly ExtraTab[];
  /** Historique d'un champ (`url`, `headers[X]`, `scripts.postResponse`…). */
  onBlame?(path: string): void;
}) {
  const { t } = useApp().i18n;
  const http = isRequest(draft) ? draft : undefined;
  const editHttp = (change: (d: RequestDraft) => RequestDraft) =>
    edit((d) => (isRequest(d) ? change(d) : d));

  const essential = useEssential();
  const names = tabsOf(draft).filter(
    (name) => !essential || (name !== "scripts" && name !== "settings"),
  );
  const [tab, setTab] = useState<string>(extra[0]?.name ?? names[0]!);
  const root = useRef<HTMLDivElement>(null);
  useRevealField(draft.id, names, setTab, root);

  return (
    <Tabs ref={root} value={tab} onValueChange={setTab}>
      <TabsList aria-label={t("request-tabs")} className="border-b border-border px-1">
        {extra.map(({ name, label }) => (
          <TabsTrigger key={name} value={name}>
            {label}
          </TabsTrigger>
        ))}
        {names.map((name) => (
          <TabsTrigger key={name} value={name}>
            {name === "body" && isGraphql(draft)
              ? t("graphql-tab-query")
              : name === "body" && isSoap(draft)
                ? t("soap-tab-envelope")
                : name === "body" && isLlm(draft)
                  ? t("llm-tab-conversation")
                  : t(`request-tab-${name}`)}
            {name === "params" && <Count value={count(http?.params)} />}
            {name === "headers" && <Count value={count(draft.headers)} />}
          </TabsTrigger>
        ))}
      </TabsList>
      {extra.map(({ name, content }) => (
        <TabsContent key={name} value={name}>
          {content}
        </TabsContent>
      ))}
      {http && (
        <TabsContent value="params" className="flex flex-col gap-4 p-3">
          <KeyValueTable
            noun="param"
            label={t("request-tab-params")}
            rows={listedParams(http.url, http.params)}
            onChange={(params) =>
              editHttp((d) => ({ ...d, params, url: urlWithParams(d.url, params) }))
            }
          />
          {!!http.pathParams?.length && (
            <div className="flex flex-col gap-2">
              <h2 className="font-semibold">{t("request-tab-path")}</h2>
              <KeyValueTable
                fixed
                label={t("request-tab-path")}
                rows={http.pathParams}
                onChange={(pathParams) => editHttp((d) => ({ ...d, pathParams }))}
              />
            </div>
          )}
        </TabsContent>
      )}
      <TabsContent value="headers" className="flex flex-col gap-4 p-3">
        <KeyValueTable
          noun="header"
          label={t("request-tab-headers")}
          suggestions={COMMON_HEADERS}
          rows={draft.headers ?? []}
          onChange={(headers) => edit((d) => ({ ...d, headers }))}
          onBlame={onBlame ? (name) => onBlame(`headers[${name}]`) : undefined}
        />
        <ImplicitHeaders collectionId={collectionId} path={path} draft={draft} />
      </TabsContent>
      <TabsContent value="body" className="flex flex-col">
        <BodyTab
          collectionId={collectionId}
          path={path}
          draft={draft}
          answeredId={answeredId}
          edit={edit}
        />
      </TabsContent>
      {!isLlm(draft) && (
        <TabsContent value="scripts" className="flex flex-col">
          <ScriptsTab
            collectionId={collectionId}
            scripts={draft.scripts}
            onChange={(scripts) => edit((d) => ({ ...d, scripts }))}
            onBlame={onBlame}
          />
        </TabsContent>
      )}
      <TabsContent value="auth">
        <AuthTab
          collectionId={collectionId}
          path={path}
          draft={draft}
          onChange={(auth) => edit((d) => ({ ...d, auth }))}
        />
      </TabsContent>
      <TabsContent value="settings">
        <SettingsTab
          settings={draft.settings}
          onChange={(value) =>
            edit((d) => {
              const next = { ...d, settings: value };
              if (!value) delete next.settings;
              return next;
            })
          }
        />
      </TabsContent>
      <TabsContent value="docs">
        <RichText
          className="p-3"
          label={t("request-docs")}
          add={t("description-add")}
          collectionId={collectionId}
          value={draft.docs ?? ""}
          onChange={(docs) => edit((d) => withDocs(d, docs))}
        />
      </TabsContent>
    </Tabs>
  );
}

function Count({ value }: { value: number }) {
  return value > 0 ? <span className="text-[0.85em] text-accent">{value}</span> : null;
}

/** En-têtes ajoutés par le cœur à l'envoi, recalculés pendant la frappe. */
function ImplicitHeaders({
  collectionId,
  path,
  draft,
}: {
  collectionId: string;
  path: string;
  draft: AnyRequestDraft;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [headers, setHeaders] = useState<readonly ImplicitHeader[]>([]);
  useEffect(() => {
    let live = true;
    const timer = setTimeout(() => {
      transport
        .requestImplicitHeaders(collectionId, path, draft)
        .then((list) => live && setHeaders(list))
        .catch(ignore);
    }, 200);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [transport, collectionId, path, draft]);
  if (headers.length === 0) return null;
  return (
    <details className="text-fg-muted">
      <summary className="w-fit cursor-pointer font-semibold">
        {t("request-headers-implicit-count", { count: headers.length })}
      </summary>
      <p className="py-1">{t("request-headers-implicit-hint")}</p>
      <dl className="grid grid-cols-[minmax(120px,1fr)_2fr] gap-x-4">
        {headers.map((header) => (
          <div key={header.name} className="contents">
            <dt className="truncate py-1">{header.name}</dt>
            <dd className="truncate py-1">
              {header.value ? (
                <TemplateText text={header.value} />
              ) : (
                (header.value ?? t("request-header-computed"))
              )}
            </dd>
          </div>
        ))}
      </dl>
    </details>
  );
}
