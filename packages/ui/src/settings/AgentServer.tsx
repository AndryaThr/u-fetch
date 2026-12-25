import { useEffect, useState } from "react";
import type { AgentCall, CoreError } from "../bindings";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Input } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { Pane, PaneHeader, PaneTitle } from "../ui/pane";
import { DataTable } from "../ui/table";

/** Serveur MCP en marche : adresse, jeton et derniers appels de la collection ouverte. */
export function AgentServer({ collectionId }: { collectionId?: string }) {
  const { i18n, agents } = useApp();
  const { t } = i18n;
  const server = useSignal(agents.server);
  const error = useSignal(agents.error);
  if (!server && !error) return null;
  const command =
    server &&
    `claude mcp add --transport http u-fetch ${server.url} --header "Authorization: Bearer ${server.token}"`;
  return (
    <Pane className="shrink-0 gap-3 border-b border-border pb-5" aria-labelledby="uf-agent-server">
      <PaneHeader className="px-5">
        <PaneTitle id="uf-agent-server">{t("mcp-server-title")}</PaneTitle>
      </PaneHeader>
      <div className="flex flex-col gap-3 px-5">
        <ErrorText error={error} />
        {server && (
          <>
            <Copied label={t("mcp-server-url")} value={server.url} />
            <Copied label={t("mcp-server-token")} value={server.token} secret />
            <p className="text-fg-muted">{t("mcp-server-token-help")}</p>
            <Button
              className="self-start"
              onClick={() => void navigator.clipboard.writeText(command!).catch(() => {})}
            >
              {t("mcp-server-copy-command")}
            </Button>
          </>
        )}
        {collectionId && <Calls key={collectionId} collectionId={collectionId} />}
      </div>
    </Pane>
  );
}

function Copied({ label, value, secret }: { label: string; value: string; secret?: boolean }) {
  const { t } = useApp().i18n;
  return (
    <div className="flex items-end gap-2">
      <div className="flex-1">
        <Field label={label}>
          <Input readOnly type={secret ? "password" : "text"} value={value} />
        </Field>
      </div>
      <Button
        aria-label={`${t("mcp-server-copy")} – ${label}`}
        onClick={() => void navigator.clipboard.writeText(value).catch(() => {})}
      >
        {t("mcp-server-copy")}
      </Button>
    </div>
  );
}

function Calls({ collectionId }: { collectionId: string }) {
  const { i18n, language, transport } = useApp();
  const { t } = i18n;
  const [calls, setCalls] = useState<AgentCall[]>();
  const [error, setError] = useState<CoreError>();
  useEffect(() => {
    transport.agentCalls(collectionId).then(setCalls, setError);
  }, [transport, collectionId]);
  return (
    <section className="flex flex-col gap-2" aria-labelledby="uf-agent-calls">
      <h3 id="uf-agent-calls" className="font-semibold">
        {t("mcp-server-calls")}
      </h3>
      <ErrorText error={error} />
      {calls?.length === 0 && <p className="text-fg-muted">{t("mcp-server-calls-none")}</p>}
      {calls && calls.length > 0 && (
        <div className="max-h-64 overflow-auto">
          <DataTable
            columns={[
              "mcp-server-call-date",
              "mcp-server-call-client",
              "mcp-server-call-tool",
              "mcp-server-call-params",
            ]}
          >
            {calls.map((call, index) => (
              <tr key={index}>
                <td className="px-2 whitespace-nowrap">
                  {new Date(call.at ?? 0).toLocaleString(language)}
                </td>
                <td className="px-2">{call.client}</td>
                <td className={call.error ? "px-2 text-danger" : "px-2"} title={call.error ?? ""}>
                  {call.tool}
                  {call.error && ` – ${call.error}`}
                </td>
                <td className="w-full max-w-0 truncate px-2 font-mono" title={call.params}>
                  {call.params}
                </td>
              </tr>
            ))}
          </DataTable>
        </div>
      )}
    </section>
  );
}

/** Demande d'accord pour l'action d'un agent. Fermer le dialogue, c'est refuser. */
export function AgentConfirm() {
  const { i18n, agents } = useApp();
  const { t } = i18n;
  const ask = useSignal(agents.asks)[0];
  if (!ask) return null;
  const refuse = () => agents.answer(ask.id, false);
  return (
    <Dialog key={ask.id} title={t("mcp-server-confirm-title")} onClose={refuse}>
      <p>
        {t("mcp-server-confirm", {
          client: ask.client,
          tool: ask.tool,
          collection: ask.collection,
        })}
      </p>
      <pre
        tabIndex={0}
        className="min-h-0 overflow-auto rounded-md border border-border p-2 whitespace-pre-wrap"
      >
        {pretty(ask.summary)}
      </pre>
      <DialogActions>
        {/* Il reçoit le focus : une touche en trop ne vaut pas un accord. */}
        <Button autoFocus onClick={refuse}>
          {t("mcp-server-confirm-refuse")}
        </Button>
        <Button variant="primary" onClick={() => agents.answer(ask.id, true)}>
          {t("mcp-server-confirm-allow")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

function pretty(json: string): string {
  try {
    return JSON.stringify(JSON.parse(json), null, 2);
  } catch {
    return json;
  }
}
