import { useState, type ReactNode } from "react";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
import { errorFacts, hasDetails, sameError, type ErrorFacts } from "../errors";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { Button } from "./button";
import { cn } from "./cn";
import { Dialog, DialogActions } from "./dialog";

/** Erreurs remplacées sans avoir été fermées : au-delà, les plus anciennes sont oubliées. */
const MAX_PAST = 20;

const missing = (list: readonly CoreError[], from: readonly CoreError[]) =>
  from.filter((error) => !list.some((other) => sameError(error, other)));

/**
 * Erreurs du cœur, traduites ; rien si tout va bien. Une liste en porte une par action,
 * la plus récente à la fin. La dernière s'affiche, avec le
 * nombre de celles qu'elle a remplacées ; elle se ferme par son bouton ou Échap, et
 * disparaît quand l'action réussit (`error` redevient vide).
 */
export function ErrorText({
  error,
  className,
  onDismiss,
}: {
  error?: CoreError | readonly (CoreError | undefined)[];
  className?: string;
  /** Pour l'appelant qui doit oublier l'erreur fermée. */
  onDismiss?(): void;
}) {
  const { i18n } = useApp();
  const { t } = i18n;
  const current = [error].flat().filter((one) => one !== undefined);
  const [seen, setSeen] = useState(current);
  const [past, setPast] = useState<readonly CoreError[]>([]);
  const [closed, setClosed] = useState<ReadonlySet<CoreError>>(new Set());
  if (current.length !== seen.length || current.some((one, index) => one !== seen[index])) {
    setSeen(current);
    // Une liste a une erreur par action : celle qui en sort est réglée, pas remplacée.
    setPast(
      current.length && !Array.isArray(error)
        ? missing(current, [...missing(seen, past), ...seen]).slice(-MAX_PAST)
        : [],
    );
  }
  const open = [...past, ...current].filter((one) => !closed.has(one));
  const shown = open.at(-1);
  if (!shown) return null;
  const dismiss = () => {
    setClosed(new Set([...closed, shown]));
    onDismiss?.();
  };
  return (
    <div
      role="alert"
      data-notice
      className={cn("uf-anim-drop flex items-start gap-2 text-danger", className)}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || e.defaultPrevented) return;
        e.stopPropagation();
        dismiss();
      }}
    >
      <Icon name="status.error" className="mt-0.5 shrink-0" />
      <span className="min-w-0 flex-1 break-words select-text">{i18n.error(shown)}</span>
      <ErrorDetails errors={[...open].reverse()} />
      <button
        type="button"
        aria-label={t("error-dismiss")}
        title={t("error-dismiss")}
        className="shrink-0 cursor-pointer rounded-sm p-0.5 hover:bg-bg-hover"
        onClick={dismiss}
      >
        <Icon name="action.close" className="size-3.5" />
      </button>
    </div>
  );
}

/** « Détails » d'une erreur, si elle en a, ou de plusieurs (la plus récente d'abord). */
export function ErrorDetails({ errors }: { errors: readonly CoreError[] }) {
  const { i18n, feedback } = useApp();
  const { t } = i18n;
  const available = useSignal(feedback.available);
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  const [last] = errors;
  if (!last || (errors.length < 2 && !hasDetails(last, i18n.error(last)))) return null;
  const facts = errors.map(errorFacts);
  const rows = ({ code, message, place, cause }: ErrorFacts) =>
    (
      [
        ["code", code],
        ["place", place],
        ["cause", cause],
        ["message", message],
      ] as const
    ).filter(([, value]) => value);
  const copy = () => {
    const text = facts
      .map((fact) => rows(fact).map(([name, value]) => `${t(`error-field-${name}`)}: ${value}`))
      .map((lines) => lines.join("\n"))
      .join("\n\n");
    void navigator.clipboard.writeText(text).then(() => setCopied(true));
  };
  return (
    <>
      <button
        type="button"
        className="shrink-0 cursor-pointer underline"
        onClick={() => {
          setCopied(false);
          setOpen(true);
        }}
      >
        {errors.length > 1 ? t("error-others", { count: errors.length - 1 }) : t("error-details")}
      </button>
      {open && (
        <Dialog
          title={t("error-details-title")}
          className="w-[min(680px,92vw)]"
          onClose={() => setOpen(false)}
        >
          <div
            role="region"
            tabIndex={0}
            aria-label={t("error-details-title")}
            className="flex min-h-0 flex-col gap-4 overflow-auto"
          >
            {errors.map((error, index) => (
              <section key={index} className="flex flex-col gap-2">
                <p className="font-semibold">{i18n.error(error)}</p>
                <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 select-text">
                  {rows(facts[index]!).map(([name, value]) => (
                    <div key={name} className="contents">
                      <dt className="text-fg-muted">{t(`error-field-${name}`)}</dt>
                      <dd className="font-output break-all whitespace-pre-wrap">{value}</dd>
                    </div>
                  ))}
                </dl>
              </section>
            ))}
          </div>
          <DialogActions>
            <Button className="mr-auto" onClick={copy}>
              <Icon name={copied ? "status.done" : "action.duplicate"} />
              {t(copied ? "error-copied" : "error-copy")}
            </Button>
            {available && (
              <Button
                onClick={() => {
                  setOpen(false);
                  // Le code seulement : un message d'erreur peut citer une adresse ou un nom.
                  const codes = [...new Set(errors.map(({ code }) => code))].join(", ");
                  feedback.open({ kind: "bug", actual: t("feedback-error", { code: codes }) });
                }}
              >
                <Icon name="app.feedback" />
                {t("feedback-open")}
              </Button>
            )}
            <Button variant="primary" onClick={() => setOpen(false)}>
              {t("diagnostics-close")}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </>
  );
}

/** Confirmation d'une action qui détruit quelque chose. */
export function ConfirmDialog({
  title,
  confirm,
  variant = "danger",
  onConfirm,
  onClose,
  children,
}: {
  title: string;
  confirm: string;
  /** `primary` : rien n'est détruit. */
  variant?: "danger" | "primary";
  onConfirm(): void;
  onClose(): void;
  children: ReactNode;
}) {
  const { t } = useApp().i18n;
  return (
    <Dialog title={title} onClose={onClose}>
      <p>{children}</p>
      <DialogActions>
        <Button onClick={onClose}>{t("collection-cancel")}</Button>
        <Button
          variant={variant}
          onClick={() => {
            onClose();
            onConfirm();
          }}
        >
          {confirm}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
