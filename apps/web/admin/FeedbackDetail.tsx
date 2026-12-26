import { Icon } from "@u-fetch/ui/icons";
import { Button } from "@u-fetch/ui/ui/button";
import { Dialog, DialogActions } from "@u-fetch/ui/ui/dialog";
import { Textarea } from "@u-fetch/ui/ui/field";
import { useState } from "react";
import { useAction, useAdmin, useData, useFormats } from "./context";
import { Card, Labelled, Refusal } from "./parts";
import { StatusForm } from "./StatusForm";

const TEXTS = ["message", "steps", "expected", "actual"] as const;

/**
 * Un feedback, en texte simple : React échappe tout, et rien n'est transformé en lien ni
 * en image.
 */
export function FeedbackDetail({ ticket }: { ticket: string }) {
  const { api, i18n, go } = useAdmin();
  const { t } = i18n;
  const { time } = useFormats();
  const { data, error, reload } = useData(ticket, () => api.detail(ticket));
  const [note, setNote] = useState<string>();
  const [asked, setAsked] = useState(false);
  const saving = useAction();
  const deleting = useAction();
  const other = (target: string) => (
    <button
      key={target}
      type="button"
      className="cursor-pointer text-accent underline"
      onClick={() => go({ ticket: target })}
    >
      {target}
    </button>
  );
  const facts = data && [
    [t("admin-ticket"), ticket],
    [t("admin-received"), time(data.createdAt)],
    [t("admin-kind"), t(`feedback-kind-${data.kind}`)],
    [t("admin-status"), t(`admin-status-${data.status}`)],
    [t("admin-source"), t(`admin-source-${data.source}`)],
    [t("admin-email"), data.email],
    [t("admin-version"), data.version],
    [t("admin-system"), data.system],
    [t("admin-language"), data.language],
    [t("admin-closed"), data.closedAt ? time(data.closedAt) : ""],
  ];
  return (
    <div className="flex flex-col gap-4">
      <div>
        <Button onClick={() => go({ ticket: "" })}>{t("admin-back")}</Button>
      </div>
      <Refusal error={error} />
      {data && facts && (
        <div className="grid items-start gap-4 lg:grid-cols-[2fr_1fr]">
          <article className="flex min-w-0 flex-col gap-4 rounded-md border border-border bg-bg p-4">
            <h2 className="text-[1.3em] font-semibold break-words">{data.title}</h2>
            {TEXTS.filter((name) => data[name]).map((name) => (
              <section key={name}>
                <h3 className="text-fg-muted">{t(`feedback-field-${name}`)}</h3>
                <p className="mt-1 break-words whitespace-pre-wrap select-text">{data[name]}</p>
              </section>
            ))}
          </article>
          <div className="flex min-w-0 flex-col gap-4">
            <Card title={t("admin-facts")}>
              <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 select-text">
                {facts
                  .filter(([, value]) => value)
                  .map(([name, value]) => (
                    <div key={name} className="contents">
                      <dt className="text-fg-muted">{name}</dt>
                      <dd className="break-all">{value}</dd>
                    </div>
                  ))}
                {data.duplicateOf && (
                  <>
                    <dt className="text-fg-muted">{t("admin-original")}</dt>
                    <dd>{other(data.duplicateOf)}</dd>
                  </>
                )}
                {data.duplicates.length > 0 && (
                  <>
                    <dt className="text-fg-muted">{t("admin-duplicates")}</dt>
                    <dd className="flex flex-wrap gap-2">{data.duplicates.map(other)}</dd>
                  </>
                )}
              </dl>
            </Card>
            <Card title={t("admin-sort")}>
              <StatusForm
                key={data.status + data.duplicateOf}
                tickets={[ticket]}
                current={data.status}
                original={data.duplicateOf ?? ""}
                onDone={reload}
              />
              <Labelled label={t("admin-note")}>
                {(id) => (
                  <Textarea
                    id={id}
                    rows={4}
                    maxLength={5000}
                    value={note ?? data.note}
                    onChange={(event) => setNote(event.target.value)}
                  />
                )}
              </Labelled>
              <Refusal error={saving.error} />
              <Button
                className="self-start"
                disabled={saving.busy || note === undefined || note === data.note}
                onClick={() =>
                  saving.run(async () => {
                    await api.update({ tickets: [ticket], note });
                    reload();
                  })
                }
              >
                {t("admin-save-note")}
              </Button>
            </Card>
            {data.history.length > 0 && (
              <Card title={t("admin-history")}>
                <ol className="flex flex-col gap-1">
                  {data.history.map(({ at, status }) => (
                    <li key={`${at}-${status}`} className="flex justify-between gap-4">
                      <span>{t(`admin-status-${status}`)}</span>
                      <time className="text-fg-muted">{time(at)}</time>
                    </li>
                  ))}
                </ol>
              </Card>
            )}
            <Button variant="danger" className="self-start" onClick={() => setAsked(true)}>
              <Icon name="action.delete" />
              {t("admin-delete")}
            </Button>
          </div>
        </div>
      )}
      {asked && (
        <Dialog title={t("admin-delete")} onClose={() => setAsked(false)}>
          <p>{t("admin-delete-text", { count: 1 })}</p>
          <Refusal error={deleting.error} />
          <DialogActions>
            <Button onClick={() => setAsked(false)}>{t("admin-cancel")}</Button>
            <Button
              variant="danger"
              disabled={deleting.busy}
              onClick={async () => {
                if (await deleting.run(() => api.remove([ticket], "")))
                  go({ ticket: "" }, { replace: true });
              }}
            >
              {t("admin-delete")}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </div>
  );
}
