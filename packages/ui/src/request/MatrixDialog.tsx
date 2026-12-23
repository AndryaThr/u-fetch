import { useEffect, useRef, useState } from "react";
import type { Change, ResponseRef } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Dialog, DialogActions } from "../ui/dialog";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";
import {
  formatMs,
  formatSize,
  initialResponse,
  reduceResponse,
  statusColor,
  type ResponseViewState,
} from "./response";
import { ResponseDiffDialog } from "./ResponseDiffDialog";

const COLOR = { added: "text-success", removed: "text-danger", modified: "text-warning" };

/** Matrice d'environnements : la même requête sur chaque environnement (plan 39). */
export function MatrixDialog({
  collectionId,
  requestId,
  onClose,
}: {
  collectionId: string;
  /** Identifiant du nœud de requête. */
  requestId: string;
  onClose(): void;
}) {
  const { i18n, transport, settings, language, environments: all } = useApp();
  const { t } = i18n;
  const { busy, error, setError, run } = useTask();
  const store = all.get(collectionId);
  const environments = useSignal(store.state);
  const [chosen, setChosen] = useState<readonly string[]>();
  const [confirming, setConfirming] = useState<readonly string[]>();
  const [envOrder, setEnvOrder] = useState<readonly string[]>([]);
  const [states, setStates] = useState<Record<string, ResponseViewState>>({});
  const [execIds, setExecIds] = useState<Record<string, number>>({});
  const [diffs, setDiffs] = useState<Record<number, readonly Change[]>>({});
  const diffing = useRef(false);
  const [elapsed, setElapsed] = useState<number>();
  const [compare, setCompare] = useState<{ a: ResponseRef; b: ResponseRef }>();
  const startedAt = useRef(0);

  useEffect(() => void store.load().catch(() => {}), [store]);

  const allEnvironments = environments?.environments ?? [];
  const selected = chosen ?? allEnvironments.map((environment) => environment.id);
  const nameOf = (envId: string) =>
    environments?.environments.find((environment) => environment.id === envId)?.name ?? envId;
  const toggle = (id: string) =>
    setChosen((previous) => {
      const current = previous ?? allEnvironments.map((environment) => environment.id);
      return current.includes(id) ? current.filter((value) => value !== id) : [...current, id];
    });

  const sendNow = () => {
    setConfirming(undefined);
    if (selected.length === 0) return;
    const order = [...selected];
    const initial: Record<string, ResponseViewState> = {};
    for (const envId of order) initial[envId] = { phase: "sending", stages: {} };
    setEnvOrder(order);
    setStates(initial);
    setExecIds({});
    setDiffs({});
    diffing.current = false;
    setElapsed(undefined);
    startedAt.current = Date.now();
    void run(async () => {
      try {
        const ids = await transport.matrixSend(collectionId, requestId, order, (message) => {
          setStates((previous) => ({
            ...previous,
            [message.envId]: reduceResponse(
              previous[message.envId] ?? initialResponse(),
              message.event,
            ),
          }));
        });
        const assigned: Record<string, number> = {};
        order.forEach((envId, index) => {
          const id = ids[index];
          if (id !== undefined) assigned[envId] = id;
        });
        setExecIds(assigned);
      } catch (reason) {
        setEnvOrder([]);
        setStates({});
        throw reason;
      }
    });
  };
  const requestSend = () => {
    if (selected.length === 0) return;
    const protectedNames = (environments?.environments ?? [])
      .filter((environment) => selected.includes(environment.id) && environment.protected)
      .map((environment) => environment.name);
    const ask = settings.get<boolean>("general.confirmations.sendProtected") !== false;
    if (protectedNames.length > 0 && ask) setConfirming(protectedNames);
    else sendNow();
  };

  const allDone = envOrder.length > 0 && envOrder.every((envId) => states[envId]?.phase === "done");
  useEffect(() => {
    if (allDone && elapsed === undefined) setElapsed(Date.now() - startedAt.current);
  }, [allDone, elapsed]);

  useEffect(() => {
    if (!allDone || diffing.current || envOrder.length < 2) return;
    const firstEnv = envOrder[0];
    if (firstEnv === undefined) return;
    const first = execIds[firstEnv];
    if (first === undefined) return;
    const targets: number[] = [];
    for (const envId of envOrder.slice(1)) {
      const id = execIds[envId];
      if (id === undefined) return;
      targets.push(id);
    }
    diffing.current = true;
    void Promise.all(
      targets.map(async (execId) => {
        const collected: Change[] = [];
        await transport.responseDiff(
          collectionId,
          { kind: "live", execId: first },
          { kind: "live", execId },
          [],
          false,
          (change) => collected.push(change),
        );
        return [execId, collected] as const;
      }),
    ).then((entries) => setDiffs(Object.fromEntries(entries)), setError);
  }, [allDone, envOrder, execIds, collectionId, transport, setError]);

  const statusOf = (envId: string): number | undefined => states[envId]?.meta?.status;
  const cell = (state: ResponseViewState | undefined) =>
    state?.phase === "failed" || state?.phase === "cancelled"
      ? "—"
      : state?.phase === "done"
        ? undefined
        : t("matrix-pending");

  return (
    <Dialog
      title={t("matrix-title")}
      className="top-[4vh] h-[92vh] max-h-[92vh] w-[min(1100px,96vw)]"
      onClose={onClose}
    >
      <section className="flex flex-col gap-2">
        <h3 className="font-semibold">{t("matrix-environments")}</h3>
        {!environments?.environments.length ? (
          <p className="text-fg-muted">{t("matrix-empty")}</p>
        ) : (
          <ul className="flex flex-wrap gap-x-4 gap-y-1">
            {environments.environments.map((environment) => (
              <li key={environment.id}>
                <label className="flex items-center gap-1.5">
                  <input
                    type="checkbox"
                    checked={selected.includes(environment.id)}
                    onChange={() => toggle(environment.id)}
                  />
                  {environment.protected && <Icon name="env.protected" className="text-warning" />}
                  {environment.name}
                </label>
              </li>
            ))}
          </ul>
        )}
        <div className="flex items-center gap-2">
          <Button variant="primary" disabled={busy || selected.length === 0} onClick={requestSend}>
            {t("matrix-send")}
          </Button>
          {elapsed !== undefined && (
            <span role="status" className="text-fg-muted">
              {t("matrix-total", { ms: formatMs(elapsed, language) })}
            </span>
          )}
        </div>
      </section>
      <ErrorText error={error} />
      <div className="min-h-0 flex-1 overflow-auto">
        {envOrder.length > 0 && (
          <table className="w-full text-left">
            <thead>
              <tr className="border-b border-border">
                <th scope="col" className="sr-only">
                  {t("matrix-status")}
                </th>
                {envOrder.map((envId, index) => (
                  <th key={envId} scope="col" className="px-2 py-1 align-top font-semibold">
                    {nameOf(envId)}
                    {index === 0 && (
                      <span className="ml-1 text-fg-muted">{t("matrix-reference")}</span>
                    )}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              <tr>
                <th scope="row" className="px-2 font-normal text-fg-muted">
                  {t("matrix-status")}
                </th>
                {envOrder.map((envId, index) => {
                  const status = statusOf(envId);
                  const referenceStatus = statusOf(envOrder[0] ?? envId);
                  const differs = index > 0 && status !== undefined && status !== referenceStatus;
                  return (
                    <td
                      key={envId}
                      className={cn("px-2", differs && "font-semibold text-danger")}
                      style={status === undefined ? undefined : { color: statusColor(status) }}
                    >
                      {status ?? cell(states[envId])}
                    </td>
                  );
                })}
              </tr>
              <tr>
                <th scope="row" className="px-2 font-normal text-fg-muted">
                  {t("matrix-duration")}
                </th>
                {envOrder.map((envId) => (
                  <td key={envId} className="px-2">
                    {states[envId]?.meta
                      ? formatMs(states[envId].meta?.timings.total ?? 0, language)
                      : cell(states[envId])}
                  </td>
                ))}
              </tr>
              <tr>
                <th scope="row" className="px-2 font-normal text-fg-muted">
                  {t("matrix-size")}
                </th>
                {envOrder.map((envId) => (
                  <td key={envId} className="px-2">
                    {states[envId]?.meta
                      ? formatSize(states[envId].meta?.size ?? 0, language)
                      : cell(states[envId])}
                  </td>
                ))}
              </tr>
            </tbody>
          </table>
        )}
        {envOrder.length > 1 && (
          <section className="flex flex-col gap-2 pt-3">
            <h3 className="font-semibold">{t("matrix-differences")}</h3>
            <div className="grid grid-cols-[repeat(auto-fit,minmax(230px,1fr))] gap-2">
              {envOrder.slice(1).map((envId) => {
                const execId = execIds[envId];
                const changes = execId === undefined ? undefined : diffs[execId];
                const referenceEnv = envOrder[0];
                const reference = referenceEnv === undefined ? undefined : execIds[referenceEnv];
                return (
                  <article
                    key={envId}
                    className="flex flex-col gap-1 rounded-md border border-border p-2"
                  >
                    <h4 className="font-semibold">{nameOf(envId)}</h4>
                    {changes === undefined ? (
                      <p className="text-fg-muted">{t("matrix-pending")}</p>
                    ) : changes.length === 0 ? (
                      <p className="text-fg-muted">{t("matrix-identical")}</p>
                    ) : (
                      <ul className="flex flex-col gap-0.5">
                        {changes.slice(0, 12).map((change) => (
                          <li key={`${change.kind}:${change.path}`} className="break-all">
                            <span className={cn("font-semibold", COLOR[change.kind])}>
                              {t(`diff-${change.kind}`)}
                            </span>{" "}
                            <code>{change.path}</code>
                          </li>
                        ))}
                        {changes.length > 12 && <li className="text-fg-muted">…</li>}
                      </ul>
                    )}
                    <Button
                      disabled={execId === undefined || reference === undefined}
                      onClick={() => {
                        if (execId === undefined || reference === undefined) return;
                        setCompare({
                          a: { kind: "live", execId: reference },
                          b: { kind: "live", execId },
                        });
                      }}
                    >
                      {t("matrix-view")}
                    </Button>
                  </article>
                );
              })}
            </div>
          </section>
        )}
      </div>
      <DialogActions>
        <Button onClick={onClose}>{t("matrix-close")}</Button>
      </DialogActions>
      {confirming && (
        <Dialog title={t("matrix-protected-title")} onClose={() => setConfirming(undefined)}>
          <p>{t("matrix-protected-confirm", { names: confirming.join(", ") })}</p>
          <DialogActions>
            <Button onClick={() => setConfirming(undefined)}>{t("matrix-close")}</Button>
            <Button variant="primary" onClick={sendNow}>
              {t("matrix-send")}
            </Button>
          </DialogActions>
        </Dialog>
      )}
      {compare && (
        <ResponseDiffDialog
          collectionId={collectionId}
          itemId={requestId}
          initialA={compare.a}
          initialB={compare.b}
          onClose={() => setCompare(undefined)}
        />
      )}
    </Dialog>
  );
}
