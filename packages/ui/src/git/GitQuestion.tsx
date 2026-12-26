import { useEffect, useState } from "react";
import type { GitAsk, QuestionKind } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Input } from "../ui/field";
import { SecretInput } from "../variables/SecretPromptDialog";

type Ask = Extract<GitAsk, { type: "ask" }>;

/** Questions qui se répondent par oui ou non. */
const YES_NO: readonly QuestionKind[] = ["hostKey", "confirm"];

/**
 * Question de git ou de SSH pendant une opération (plan 85) : passphrase, compte,
 * empreinte d'un serveur inconnu. Fermer la fenêtre annule l'opération.
 */
export function GitQuestion() {
  const { transport } = useApp();
  const [asks, setAsks] = useState<readonly Ask[]>([]);
  useEffect(() => {
    let live = true;
    void transport.onGitAsk((event) => {
      if (!live) return;
      setAsks((all) =>
        event.type === "ask" ? [...all, event] : all.filter((ask) => ask.id !== event.id),
      );
    });
    return () => {
      live = false;
    };
  }, [transport]);
  const ask = asks[0];
  if (!ask) return null;
  return (
    <QuestionDialog
      key={ask.id}
      ask={ask}
      onAnswer={(answer, keep) => {
        setAsks((all) => all.filter(({ id }) => id !== ask.id));
        void transport.gitAskAnswer(ask.id, answer, keep);
      }}
    />
  );
}

function QuestionDialog({
  ask: { question },
  onAnswer,
}: {
  ask: Ask;
  onAnswer(answer: string | null, keep: boolean): void;
}) {
  const { t } = useApp().i18n;
  const [value, setValue] = useState("");
  const [keep, setKeep] = useState(false);
  const { kind, repository, subject, fingerprint, text, again, agent } = question;
  const cancel = () => onAnswer(null, false);
  const direct = YES_NO.includes(kind);
  const label = t(`git-ask-${kind}-label`);
  return (
    <Dialog title={t(`git-ask-${kind}-title`)} onClose={cancel}>
      <form
        className="flex flex-col gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (direct) onAnswer("yes", false);
          else if (value) onAnswer(value, keep);
        }}
      >
        {(kind === "other" || kind === "confirm") && (
          <p className="whitespace-pre-wrap select-text">{text}</p>
        )}
        {kind === "hostKey" && <p>{t("git-ask-hostKey-text")}</p>}
        <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 select-text">
          {[
            [t("git-ask-repository"), repository],
            [t(`git-ask-${kind}-subject`), subject],
            [t("git-ask-fingerprint"), fingerprint],
          ]
            .filter(([, value]) => value)
            .map(([name, value]) => (
              <div key={name} className="contents">
                <dt className="text-fg-muted">{name}</dt>
                <dd className="break-all">{value}</dd>
              </div>
            ))}
        </dl>
        {again && (
          <p role="alert" className="text-danger">
            {t("git-ask-again")}
          </p>
        )}
        {kind === "username" ? (
          <Field label={label}>
            <Input autoFocus value={value} onChange={(e) => setValue(e.target.value)} />
          </Field>
        ) : (
          !direct && <SecretInput label={label} value={value} onChange={setValue} />
        )}
        {agent && (
          <label className="flex items-center gap-2">
            <input type="checkbox" checked={keep} onChange={(e) => setKeep(e.target.checked)} />
            {t("git-ask-keep")}
          </label>
        )}
        {!direct && <p className="text-fg-muted">{t("git-ask-private")}</p>}
        <DialogActions>
          {/* Pour une empreinte, il reçoit le focus : une touche en trop n'accepte rien. */}
          <Button autoFocus={direct} onClick={cancel}>
            {t("collection-cancel")}
          </Button>
          <Button type="submit" variant="primary" disabled={!direct && !value}>
            {t(kind === "hostKey" ? "git-ask-accept" : "git-ask-continue")}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}
