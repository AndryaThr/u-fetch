import { useEffect, useState } from "react";
import type { AssistantOutcome, AssistantStatus, CoreError, Proposal } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Textarea } from "../ui/field";
import { ErrorText } from "../ui/notice";

interface Turn {
  id: number;
  role: "user" | "assistant";
  text: string;
}

/** Libellé traduit d'un type de changement sémantique. */
function changeKind(t: (id: string) => string, kind: string): string {
  if (kind === "added") return t("assistant-proposal-field-add");
  if (kind === "removed") return t("assistant-proposal-field-remove");
  return t("assistant-proposal-field-change");
}

/**
 * Assistant IA local (plan 63), chargé à la demande : conversation, demande
 * jointe (réponse, erreur, diff) et propositions relues puis appliquées.
 */
export default function AssistantDialog({
  collectionId,
  onClose,
}: {
  collectionId: string;
  onClose(): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [status, setStatus] = useState<AssistantStatus>();
  const [turns, setTurns] = useState<Turn[]>([]);
  const [prompt, setPrompt] = useState("");
  const [context, setContext] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<CoreError>();
  const [proposals, setProposals] = useState<Proposal[]>([]);

  useEffect(() => {
    let live = true;
    transport.assistantStatus(collectionId).then(
      (next) => {
        if (live) setStatus(next);
      },
      (reason: CoreError) => {
        if (live) setError(reason);
      },
    );
    return () => {
      live = false;
    };
  }, [transport, collectionId]);

  const ready = Boolean(status?.enabled && status.configured);

  const send = async () => {
    const text = prompt.trim();
    if (!text || busy) return;
    setError(undefined);
    setBusy(true);
    let id = Date.now();
    setTurns((all) => [...all, { id: id++, role: "user", text }]);
    try {
      // Le fil précédent voyage avec la demande : le cœur ne garde pas d'état
      // de conversation entre deux tours.
      const history = turns
        .map(
          (turn) =>
            `${turn.role === "user" ? t("assistant-you") : t("assistant-assistant")}: ${turn.text}`,
        )
        .join("\n");
      const joined = [context.trim() ? `${t("assistant-context")}:\n${context}` : "", history]
        .filter(Boolean)
        .join("\n\n");
      const outcome: AssistantOutcome = await transport.assistantSend(
        collectionId,
        text,
        joined || null,
      );
      setTurns((all) => [
        ...all,
        { id: id++, role: "assistant", text: outcome.text || t("assistant-empty") },
      ]);
      setProposals((all) => [...all, ...outcome.proposals]);
      setPrompt("");
    } catch (reason) {
      setError(reason as CoreError);
    } finally {
      setBusy(false);
    }
  };

  const apply = async (proposal: Proposal) => {
    setError(undefined);
    try {
      await transport.assistantApply(collectionId, proposal.path, proposal.after);
      setProposals((all) => all.filter((other) => other.id !== proposal.id));
      setTurns((all) => [
        ...all,
        {
          id: Date.now(),
          role: "assistant",
          text: t("assistant-proposal-applied", { path: proposal.path }),
        },
      ]);
    } catch (reason) {
      setError(reason as CoreError);
    }
  };

  const ignore = (proposal: Proposal) => {
    setProposals((all) => all.filter((other) => other.id !== proposal.id));
  };

  const preset = (id: string) => setPrompt(t(id));

  return (
    <Dialog title={t("assistant-title")} onClose={onClose} className="w-[min(780px,94vw)]">
      <p className="text-fg-muted">{t("assistant-intro")}</p>
      {status && !status.enabled && <p role="status">{t("assistant-disabled")}</p>}
      {status?.enabled && !status.configured && (
        <p role="status">{t("assistant-not-configured")}</p>
      )}
      {status?.enabled && status.configured && !status.hasKey && (
        <p role="status">{t("assistant-no-key")}</p>
      )}
      {status?.enabled && status.model && (
        <p className="text-fg-muted">{t("assistant-model", { model: status.model })}</p>
      )}
      <div
        role="log"
        aria-label={t("assistant-title")}
        className="flex max-h-64 min-h-24 flex-col gap-2 overflow-auto rounded-md border border-border p-2"
      >
        {turns.length === 0 && <p className="text-fg-muted">{t("assistant-empty")}</p>}
        {turns.map((turn) => (
          <article key={turn.id} className="flex flex-col gap-1">
            <strong>{t(turn.role === "user" ? "assistant-you" : "assistant-assistant")}</strong>
            <p className="whitespace-pre-wrap">{turn.text}</p>
          </article>
        ))}
      </div>
      {proposals.length > 0 && (
        <section aria-label={t("assistant-proposals")} className="flex flex-col gap-2">
          <h2 className="font-semibold">{t("assistant-proposals")}</h2>
          <ol className="flex max-h-64 flex-col gap-2 overflow-auto">
            {proposals.map((proposal) => {
              const additions = proposal.changes.reduce((sum, change) => sum + change.additions, 0);
              const deletions = proposal.changes.reduce((sum, change) => sum + change.deletions, 0);
              return (
                <li key={proposal.id} className="rounded-md border border-border p-2">
                  <h3 className="font-semibold">
                    {t("assistant-proposal-title", {
                      path: proposal.path,
                      kind: proposal.kind,
                    })}
                  </h3>
                  <p className="text-fg-muted">
                    {t("assistant-proposal-changes", {
                      count: proposal.changes.length,
                      additions,
                      deletions,
                    })}
                  </p>
                  {proposal.changes.length === 0 ? (
                    <p>{t("assistant-proposal-empty")}</p>
                  ) : (
                    <ul className="font-editor text-fg-muted">
                      {proposal.changes.map((change, index) => (
                        <li key={index}>
                          <span>{change.path}</span> <span>{changeKind(t, change.kind)}</span>
                          {change.after != null && <code>{change.after}</code>}
                        </li>
                      ))}
                    </ul>
                  )}
                  {proposal.validation.length > 0 && (
                    <p role="status">
                      {t("assistant-proposal-validation", {
                        messages: proposal.validation.join(" · "),
                      })}
                    </p>
                  )}
                  <div className="flex justify-end gap-2 pt-2">
                    <Button onClick={() => ignore(proposal)}>
                      {t("assistant-proposal-ignore")}
                    </Button>
                    <Button variant="primary" onClick={() => void apply(proposal)}>
                      {t("assistant-proposal-apply")}
                    </Button>
                  </div>
                </li>
              );
            })}
          </ol>
        </section>
      )}
      {error && <ErrorText error={error} />}
      <div className="flex flex-wrap gap-2">
        <Button variant="ghost" onClick={() => preset("assistant-tests-prompt")}>
          {t("assistant-tests-preset")}
        </Button>
        <Button variant="ghost" onClick={() => preset("assistant-explain-prompt")}>
          {t("assistant-explain-preset")}
        </Button>
        <Button variant="ghost" onClick={() => preset("assistant-draft-prompt")}>
          {t("assistant-draft-preset")}
        </Button>
      </div>
      <label className="flex flex-col gap-1">
        {t("assistant-prompt")}
        <Textarea
          aria-label={t("assistant-prompt")}
          placeholder={t("assistant-prompt-placeholder")}
          value={prompt}
          onChange={(event) => setPrompt(event.target.value)}
        />
      </label>
      <label className="flex flex-col gap-1">
        {t("assistant-context")}
        <Textarea
          aria-label={t("assistant-context")}
          placeholder={t("assistant-context-placeholder")}
          value={context}
          onChange={(event) => setContext(event.target.value)}
        />
      </label>
      <DialogActions>
        <Button onClick={onClose}>{t("assistant-close")}</Button>
        <Button
          variant="primary"
          disabled={!ready || busy || prompt.trim() === ""}
          onClick={() => void send()}
        >
          {busy ? t("assistant-sending") : t("assistant-send")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
