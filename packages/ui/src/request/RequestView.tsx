import { useCallback, useEffect, useState, type KeyboardEvent } from "react";
import { DiagnosticsDialog, FieldBlameDialog, MatrixDialog, RealtimeView } from "../advanced";
import type { CoreError, DesktopOnly as DesktopOnlyParts, JsonValue } from "../bindings";
import { useApp } from "../context";
import { EnvironmentSelect, ProtectedConfirm } from "../environments/EnvironmentSelect";
import { DesktopOnly, useEssential } from "../essential";
import { Icon } from "../icons";
import { useAnswer, useRevision, useSettled } from "../panel/hooks";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { Pane } from "../ui/pane";
import { cn } from "../ui/cn";
import { Empty } from "../ui/empty";
import { Menu, MenuItem } from "../ui/menu";
import { Panel, PanelGroup, PanelHandle } from "../ui/resizable";
import type { Protocol } from "../realtime/model";
import type { RequestSplit } from "../uiState";
import { SecretPromptDialog } from "../variables/SecretPromptDialog";
import { VariablesDialog } from "../variables/VariablesDialog";
import { isLlm, isRequest, isSubscription, type AnyRequestDraft } from "./model";
import { ResponseDiffDialog } from "./ResponseDiffDialog";
import { RequestBar, RequestTabs } from "./RequestEditor";
import { ResponsePane } from "./ResponsePane";
import { UrlVariables } from "./UrlVariables";
import { useDraft } from "./useRequest";
import { ErrorText } from "../ui/notice";

/** Fichiers dont la requête s'ouvre comme une session (plan 41). */
const SESSION = /\.(ws|sse|sio|grpc|mqtt|mcp)\.yaml$/;

type OpenDialog = "variables" | "diagnostics";
const ignore = () => {};

/** Requête, puis réponse, avec une poignée entre les deux. */
export function RequestView({
  collectionId,
  requestId,
  split,
  onSplitToggle,
  onSplitResize,
}: {
  collectionId: string;
  requestId: string;
  split: RequestSplit;
  onSplitToggle(): void;
  onSplitResize(size: number): void;
}) {
  const { i18n, transport, settings, runs, environments: allEnvironments, navigation } = useApp();
  const { t } = i18n;
  const essential = useEssential();
  const { path, draft, edit, save, saveState, saveError, loadError, missing } = useDraft(
    collectionId,
    requestId,
  );
  const limits = useLimits(collectionId, path, draft);
  /** Une authentification du bureau : rien ne part sans elle. */
  const refused = Boolean(limits?.auth);
  const run = runs.get(collectionId, requestId);
  const { response, execId, reports, missingSecret, saving, notice } = useSignal(run.state);
  useSignal(settings.effective);
  const environments = useSignal(allEnvironments.get(collectionId).state);
  const [dialog, setDialog] = useState<OpenDialog>();
  /** Envoi à confirmer ; `save` : la réponse ira dans un fichier. */
  const [confirming, setConfirming] = useState<{ save: boolean }>();
  const [comparing, setComparing] = useState(false);
  const [matrix, setMatrix] = useState(false);
  const [blamePath, setBlamePath] = useState<string>();
  const showBlame = essential ? undefined : setBlamePath;
  const [error, setError] = useState<CoreError>();

  if (!draft || !path) {
    const failed = loadError !== undefined || missing;
    return (
      <Pane className="flex-1">
        {failed ? (
          <Empty
            illustration="load-error"
            text={loadError ? i18n.error(loadError) : t("request-missing")}
          />
        ) : (
          <p role="status" className="p-4 text-fg-muted">
            {t("request-loading")}
          </p>
        )}
      </Pane>
    );
  }

  const protocol = isSubscription(draft) ? "graphql" : SESSION.exec(path)?.[1];
  if (essential && (protocol || !isRequest(draft))) return <DesktopOnly />;
  if (protocol) {
    return (
      <RealtimeView
        protocol={protocol as Protocol}
        collectionId={collectionId}
        path={path}
        run={run}
        draft={draft}
        edit={edit}
        save={save}
        saveState={saveState}
        saveError={saveError}
        split={split}
        onSplitToggle={onSplitToggle}
        onSplitResize={onSplitResize}
      />
    );
  }

  const environment = environments?.environments.find((env) => env.active);
  const sending = response.phase === "sending";
  const sendNow = (save = false) => {
    setConfirming(undefined);
    run.send(path, draft, save);
  };
  const trySend = (save = false) => {
    if (sending || refused) return;
    const ask = settings.get<boolean>("general.confirmations.sendProtected") !== false;
    if (environment?.protected && ask) setConfirming({ save });
    else sendNow(save);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    // React fait aussi remonter les touches des dialogues ouverts d'ici.
    if (!e.ctrlKey || !e.currentTarget.contains(e.target as Node)) return;
    if (e.key === "Enter") trySend();
    else if (e.key.toLowerCase() === "s") void save();
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
  const stacked = split.orientation === "horizontal";

  return (
    <div className="flex min-h-0 flex-1 flex-col" onKeyDownCapture={onKeyDown}>
      <Pane className="shrink-0 gap-2 border-b border-border p-3">
        <div className="flex items-center gap-2">
          <h1 className="min-w-0 truncate font-semibold">{draft.name}</h1>
          <span
            role="status"
            className={cn("flex-1 text-fg-muted", saveState === "error" && "text-danger")}
          >
            {saveState === "saved" && t("request-saved")}
            {saveState === "error" && t("request-save-error")}
            {(saveState === "pending" || saveState === "saving") && t("request-saving")}
          </span>
          <EnvironmentSelect collectionId={collectionId} onError={setError} />
          {(
            [
              ["variables", "env.manage", "variables-manage"],
              ["code", "action.code", "codegen-title"],
              ["diagnostics", "action.check", "diagnostics-title"],
            ] as const
          )
            .filter(([name]) => !essential || name !== "diagnostics")
            .map(([name, icon, label]) => (
              <Button
                key={name}
                variant="ghost"
                size="icon"
                aria-label={t(label)}
                title={t(label)}
                onClick={() => (name === "code" ? navigation.showSection("code") : setDialog(name))}
              >
                <Icon name={icon} />
              </Button>
            ))}
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("compare-open")}
            title={t("compare-open")}
            disabled={response.phase !== "done"}
            onClick={() => setComparing(true)}
          >
            <Icon name="action.compare" />
          </Button>
          {!essential && (
            <Button
              variant="ghost"
              size="icon"
              aria-label={t("matrix-open")}
              title={t("matrix-open")}
              onClick={() => setMatrix(true)}
            >
              <Icon name="action.matrix" />
            </Button>
          )}
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("action-split-toggle")}
            title={t("action-split-toggle")}
            onClick={onSplitToggle}
          >
            <Icon name={stacked ? "layout.columns" : "layout.stacked"} />
          </Button>
        </div>
        <div className="flex items-center gap-2">
          <RequestBar draft={draft} edit={edit} onError={setError} onBlame={showBlame} />
          {sending ? (
            <Button className="h-9 min-w-28" onClick={run.cancel}>
              {t("request-cancel")}
            </Button>
          ) : (
            <div className="flex">
              <Button
                variant="primary"
                className="h-9 min-w-28 rounded-r-none"
                disabled={refused}
                title={t("request-send-shortcut")}
                onClick={() => trySend()}
              >
                <Icon name="action.send" />
                {t("request-send")}
              </Button>
              <Menu
                trigger={
                  <Button
                    variant="primary"
                    className="h-9 rounded-l-none border-l border-l-bg px-1"
                    disabled={refused}
                    aria-label={t("request-send-more")}
                    title={t("request-send-more")}
                  >
                    <Icon name="action.down" />
                  </Button>
                }
              >
                <MenuItem onSelect={() => trySend(true)}>
                  <Icon name="action.export" />
                  {t("request-send-save")}
                </MenuItem>
              </Menu>
            </div>
          )}
        </div>
        <UrlVariables collectionId={collectionId} path={path} url={draft.url ?? ""} />
        {essential ? (
          <Limits limits={limits} />
        ) : (
          <UnverifiedTls collectionId={collectionId} path={path} draft={draft} />
        )}
        <ErrorText error={[saveError, error]} />
      </Pane>

      <PanelGroup
        key={split.orientation}
        orientation={stacked ? "vertical" : "horizontal"}
        className="min-h-0 flex-1"
      >
        <Panel id="request" minSize={140} className="flex">
          <Pane className="flex-1">
            <RequestTabs
              collectionId={collectionId}
              path={path}
              draft={draft}
              edit={edit}
              answeredId={response.phase === "done" ? execId : undefined}
              onBlame={showBlame}
            />
          </Pane>
        </Panel>
        <PanelHandle
          orientation={stacked ? "vertical" : "horizontal"}
          aria-label={t("request-split-label")}
        />
        <Panel
          id="response"
          className="flex"
          defaultSize={split.size}
          minSize={140}
          // Enregistrée en pixels : en proportion, elle rétrécirait à chaque ouverture, quand
          // les variables de l'URL s'affichent au-dessus.
          groupResizeBehavior="preserve-pixel-size"
          onResize={({ inPixels }) => {
            if (inPixels > 0) onSplitResize(Math.round(inPixels));
          }}
        >
          <ResponsePane
            state={response}
            execId={execId}
            reports={reports}
            saving={saving}
            notice={notice}
            onCancel={run.cancel}
            reception={{
              onAccept: run.accept,
              onReceive: run.receive,
              onResume: run.resume,
              onTimeout: essential
                ? undefined
                : () =>
                    navigation.goToField(collectionId, {
                      itemId: requestId,
                      field: "settings.timeoutMs",
                    }),
            }}
            onContinue={({ text, calls }) =>
              edit((d) => {
                if (!isLlm(d)) return d;
                const said = { role: "assistant" as const, content: text };
                const next = calls.length
                  ? calls.map(({ id }) => ({ role: "tool" as const, content: "", toolCallId: id }))
                  : [{ role: "user" as const, content: "" }];
                return {
                  ...d,
                  messages: [
                    ...(d.messages ?? []),
                    calls.length ? { ...said, toolCalls: calls } : said,
                    ...next,
                  ],
                };
              })
            }
            onAssertion={
              essential || isLlm(draft)
                ? undefined
                : (code) =>
                    edit((d) => {
                      if (isLlm(d)) return d;
                      const before = d.scripts?.postResponse?.trimEnd();
                      const postResponse = before ? `${before}\n${code}` : code;
                      return { ...d, scripts: { ...d.scripts, postResponse } };
                    })
            }
            onSchema={
              essential || isLlm(draft)
                ? undefined
                : (schema) =>
                    edit((d) => {
                      if (isLlm(d)) return d;
                      const { schema: _, ...rest } = d.expect ?? {};
                      if (schema !== undefined) return { ...d, expect: { ...rest, schema } };
                      return { ...d, expect: Object.keys(rest).length ? rest : undefined };
                    })
            }
            hasSchema={!isLlm(draft) && draft.expect?.schema !== undefined}
            onPage={(id, url, type, asked) =>
              transport.responsePage(
                collectionId,
                path,
                draft as unknown as JsonValue,
                id,
                url,
                type,
                asked,
              )
            }
            onSnapshot={
              essential
                ? undefined
                : (id, meta, name, ignore) =>
                    transport.snapshotSave(collectionId, path, name, id, meta as JsonValue, ignore)
            }
          />
        </Panel>
      </PanelGroup>

      {dialog === "variables" && (
        <VariablesDialog collectionId={collectionId} onClose={() => setDialog(undefined)} />
      )}
      {dialog === "diagnostics" && (
        <DiagnosticsDialog collectionId={collectionId} onClose={() => setDialog(undefined)} />
      )}
      {missingSecret && (
        <SecretPromptDialog
          collectionId={collectionId}
          envId={environment?.id ?? "collection"}
          name={missingSecret}
          onClose={run.dismissSecret}
          onSaved={() => sendNow()}
        />
      )}
      {confirming && (
        <ProtectedConfirm
          environment={environment?.name ?? ""}
          onConfirm={() => sendNow(confirming.save)}
          onClose={() => setConfirming(undefined)}
        />
      )}
      {comparing && (
        <ResponseDiffDialog
          collectionId={collectionId}
          itemId={draft.id}
          liveExecId={response.phase === "done" ? execId : undefined}
          onClose={() => setComparing(false)}
        />
      )}
      {matrix && (
        <MatrixDialog
          collectionId={collectionId}
          requestId={requestId}
          onClose={() => setMatrix(false)}
        />
      )}
      {blamePath !== undefined && (
        <FieldBlameDialog
          key={`${draft.id}:${blamePath}`}
          collectionId={collectionId}
          itemId={draft.id}
          path={blamePath}
          onClose={() => setBlamePath(undefined)}
        />
      )}
    </div>
  );
}

/** Ce que le brouillon demande et que cette version ne sait pas faire, dossiers compris. */
function useLimits(collectionId: string, path: string | undefined, draft?: AnyRequestDraft) {
  const { transport } = useApp();
  const essential = useEssential();
  const settled = useSettled(draft, 200);
  const revision = useRevision(collectionId);
  const { value } = useAnswer(
    useCallback(
      () =>
        essential && path && settled && isRequest(settled)
          ? transport.requestDesktopOnly(collectionId, path, settled as unknown as JsonValue)
          : Promise.resolve(undefined),
      // La révision relance la question : un dossier parent a pu changer.
      // oxlint-disable-next-line react-hooks/exhaustive-deps
      [transport, essential, collectionId, path, settled, revision],
    ),
  );
  return value;
}

function Limits({ limits }: { limits?: DesktopOnlyParts }) {
  const { i18n } = useApp();
  if (!limits?.auth && !limits?.scripts) return null;
  const line = (text: string, blocking: boolean) => (
    <p
      role={blocking ? "alert" : "status"}
      className={cn("flex items-start gap-1.5", blocking ? "text-danger" : "text-warning")}
    >
      <Icon name={blocking ? "status.error" : "status.info"} className="mt-0.5" />
      {text}
    </p>
  );
  return (
    <>
      {limits.auth &&
        line(
          i18n.error({
            code: "desktop-only-auth",
            args: { type: i18n.t(`auth-type-${limits.auth}`) },
          }),
          true,
        )}
      {limits.scripts && line(i18n.t("desktop-only-scripts"), false)}
    </>
  );
}

/** Rappel permanent tant que la requête, ou ce dont elle hérite, ne vérifie pas TLS. */
function UnverifiedTls({
  collectionId,
  path,
  draft,
}: {
  collectionId: string;
  path: string;
  draft: AnyRequestDraft;
}) {
  const { i18n, transport, settings } = useApp();
  const defaults = useSignal(settings.effective);
  const [verified, setVerified] = useState(true);
  const own = draft.settings?.verifyTls;
  useEffect(() => {
    let live = true;
    transport
      .requestVerifiesTls(collectionId, path, draft)
      .then((value) => live && setVerified(value))
      .catch(ignore);
    return () => {
      live = false;
    };
    // Seul ce réglage du brouillon change la réponse : inutile d'interroger à chaque frappe.
    // oxlint-disable-next-line react-hooks/exhaustive-deps
  }, [transport, collectionId, path, own, defaults]);
  if (verified) return null;
  return (
    <p role="status" className="flex items-center gap-1.5 text-warning">
      <Icon name="status.unverified" />
      {i18n.t("request-tls-unverified")}
    </p>
  );
}
