import { useEffect, useId, useState, type ReactNode } from "react";
import type { FeedbackDraft, FeedbackKind, FeedbackTechnical, Finding } from "../bindings";
import { useApp } from "../context";
import { useEssential } from "../essential";
import { Icon } from "../icons";
import { useKept } from "../panel/hooks";
import { siteUrl } from "../site";
import { Button } from "../ui/button";
import { Choices } from "../ui/choice";
import { Dialog, DialogActions } from "../ui/dialog";
import { Input, Textarea } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";

const KINDS: readonly FeedbackKind[] = ["bug", "improvement", "remark", "other"];
/** Mêmes limites que `uf_model::feedback`, que le serveur contrôle. */
const TITLE_MAX = 120;
const MESSAGE_MAX = 5_000;
const DETAIL_MAX = 2_000;
const EMAIL_MAX = 254;

const EMPTY = {
  kind: "bug" as FeedbackKind,
  title: "",
  message: "",
  steps: "",
  expected: "",
  actual: "",
  email: "",
};
type Written = typeof EMPTY;
const DETAILS = ["steps", "expected", "actual"] as const;

/** Libellé au-dessus de son champ, avec une aide facultative. */
function Labelled({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children(id: string, hintId: string | undefined): ReactNode;
}) {
  const id = useId();
  const hintId = hint ? `${id}-hint` : undefined;
  return (
    <div className="flex flex-col gap-1">
      <label htmlFor={id}>{label}</label>
      {children(id, hintId)}
      {hint && (
        <p id={hintId} className="text-fg-muted">
          {hint}
        </p>
      )}
    </div>
  );
}

/**
 * Formulaire de feedback (plan 80). Rien ne part avant « Envoyer » ; un échec garde le
 * brouillon et n'essaie pas de nouveau tout seul.
 */
export function FeedbackDialog() {
  const { i18n, language, transport, feedback } = useApp();
  const { t } = i18n;
  const essential = useEssential();
  const [kept, keep] = useKept<Written>("feedback");
  const [written, setWritten] = useState<Written>(() => {
    const filled = feedback.opened() ?? {};
    const draft = { ...EMPTY, ...kept };
    // Une erreur remplit ce que l'utilisateur n'a pas encore écrit.
    for (const [name, value] of Object.entries(filled))
      if (name === "kind" || !draft[name as keyof Written]) Object.assign(draft, { [name]: value });
    return draft;
  });
  const [technical, setTechnical] = useState<FeedbackTechnical | null>(null);
  // Sur le bureau, seul part ce que l'utilisateur a écrit ou coché.
  const [joined, setJoined] = useState(essential);
  const [findings, setFindings] = useState<readonly Finding[]>([]);
  const [ticket, setTicket] = useState<string>();
  const [start] = useState(() => performance.now());
  const { busy, error, setError, run } = useTask();

  useEffect(() => {
    void feedback.technical(language).then(setTechnical, () => {});
  }, [feedback, language]);

  const write = (change: Partial<Written>) => {
    const next = { ...written, ...change };
    setWritten(next);
    setFindings([]);
    keep(next);
  };
  const isBug = written.kind === "bug";

  const send = (accepted: boolean) =>
    run(async () => {
      const draft: FeedbackDraft = {
        ...written,
        ...(!isBug && { steps: "", expected: "", actual: "" }),
        technical: joined ? technical : null,
      };
      const found = accepted ? [] : await transport.feedbackCheck(draft);
      setFindings(found);
      if (found.length > 0) return;
      const elapsed = Math.round(performance.now() - start);
      const receipt = await transport.feedbackSend(draft, elapsed);
      keep(undefined);
      setTicket(receipt.ticket);
    });

  if (ticket)
    return (
      <Dialog title={t("feedback-sent-title")} onClose={feedback.close}>
        <p role="status">{t("feedback-sent-text")}</p>
        <p className="font-output text-[1.3em] select-all">{ticket}</p>
        <p className="text-fg-muted">{t("feedback-sent-delete")}</p>
        <DialogActions>
          <Button variant="primary" autoFocus onClick={feedback.close}>
            {t("diagnostics-close")}
          </Button>
        </DialogActions>
      </Dialog>
    );

  const fields = [...new Set(findings.map((finding) => finding.path))];
  return (
    <Dialog
      title={t("feedback-title")}
      className="top-[6vh] max-h-[88vh] w-[min(620px,94vw)]"
      onClose={feedback.close}
    >
      <form
        className="flex min-h-0 flex-col gap-3"
        onSubmit={(event) => {
          event.preventDefault();
          void send(false);
        }}
      >
        <div className="-mx-1 flex min-h-0 flex-col gap-3 overflow-auto px-1 pb-1">
          <p className="text-fg-muted">{t("feedback-text")}</p>
          <Choices
            label={t("feedback-kind")}
            name="feedback-kind"
            value={written.kind}
            options={KINDS.map((value) => ({ value, label: t(`feedback-kind-${value}`) }))}
            onChange={(kind) => write({ kind })}
          />
          <Labelled label={t("feedback-field-title")}>
            {(id) => (
              <Input
                id={id}
                required
                autoFocus
                maxLength={TITLE_MAX}
                value={written.title}
                onChange={(e) => write({ title: e.target.value })}
              />
            )}
          </Labelled>
          <Labelled label={t("feedback-field-message")} hint={t("feedback-message-hint")}>
            {(id, hintId) => (
              <Textarea
                id={id}
                aria-describedby={hintId}
                required
                rows={5}
                spellCheck
                maxLength={MESSAGE_MAX}
                value={written.message}
                onChange={(e) => write({ message: e.target.value })}
              />
            )}
          </Labelled>
          {isBug &&
            DETAILS.map((name) => (
              <Labelled key={name} label={t(`feedback-field-${name}`)}>
                {(id) => (
                  <Textarea
                    id={id}
                    rows={name === "steps" ? 3 : 2}
                    spellCheck
                    maxLength={DETAIL_MAX}
                    value={written[name]}
                    onChange={(e) => write({ [name]: e.target.value })}
                  />
                )}
              </Labelled>
            ))}
          <Labelled label={t("feedback-field-email")} hint={t("feedback-email-hint")}>
            {(id, hintId) => (
              <Input
                id={id}
                type="email"
                autoComplete="email"
                aria-describedby={hintId}
                maxLength={EMAIL_MAX}
                value={written.email}
                onChange={(e) => write({ email: e.target.value })}
              />
            )}
          </Labelled>
          {technical && (
            <fieldset className="rounded-md border border-border p-3">
              <label className="flex cursor-pointer items-center gap-2">
                <input
                  type="checkbox"
                  checked={joined}
                  onChange={(e) => setJoined(e.target.checked)}
                />
                {t("feedback-technical")}
              </label>
              <dl className="mt-2 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 select-text">
                {(["version", "system", "language"] as const).map((name) => (
                  <div key={name} className="contents">
                    <dt className="text-fg-muted">{t(`feedback-technical-${name}`)}</dt>
                    <dd className="font-output">{technical[name]}</dd>
                  </div>
                ))}
              </dl>
            </fieldset>
          )}
          {fields.length > 0 && (
            <div role="alert" className="flex gap-2 rounded-md border border-warning p-3">
              <Icon name="status.warning" className="mt-0.5 text-warning" />
              <div>
                <p className="font-semibold">{t("feedback-secret-title")}</p>
                <ul className="list-disc pl-5">
                  {findings.map((finding) => (
                    <li key={finding.path + finding.fingerprint}>
                      {t(`feedback-field-${finding.path}`)} : {t(`scan-rule-${finding.rule}`)}
                    </li>
                  ))}
                </ul>
                <p className="mt-1">{t("feedback-secret-text")}</p>
              </div>
            </div>
          )}
        </div>
        <ErrorText error={error} onDismiss={() => setError(undefined)} />
        <div className="flex flex-wrap items-center justify-between gap-2">
          <a
            href={siteUrl(language, "legal/privacy/")}
            target="_blank"
            rel="noreferrer"
            className="text-accent underline"
            onClick={(event) => {
              event.preventDefault();
              void transport.openExternal(siteUrl(language, "legal/privacy/"));
            }}
          >
            {t("feedback-privacy")}
          </a>
          <DialogActions>
            <Button type="button" onClick={feedback.close}>
              {t("collection-cancel")}
            </Button>
            {fields.length > 0 ? (
              <Button type="button" variant="danger" disabled={busy} onClick={() => send(true)}>
                {t("feedback-send-anyway")}
              </Button>
            ) : (
              <Button type="submit" variant="primary" disabled={busy}>
                <Icon name="action.send" />
                {t(busy ? "feedback-sending" : "feedback-send")}
              </Button>
            )}
          </DialogActions>
        </div>
      </form>
    </Dialog>
  );
}
