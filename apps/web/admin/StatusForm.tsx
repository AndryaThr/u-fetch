import { Button } from "@u-fetch/ui/ui/button";
import { Input, Select } from "@u-fetch/ui/ui/field";
import { useState } from "react";
import { STATUSES, type Status } from "./api";
import { useAction, useAdmin } from "./context";
import { Labelled, Refusal } from "./parts";

/** Change le statut d'un ou de plusieurs feedbacks ; un doublon nomme son original. */
export function StatusForm({
  tickets,
  current = "todo",
  original: known = "",
  onDone,
}: {
  tickets: string[];
  current?: Status;
  original?: string;
  onDone(): void;
}) {
  const { api, i18n } = useAdmin();
  const { t } = i18n;
  const [status, setStatus] = useState<Status>(current);
  const [original, setOriginal] = useState(known);
  const { busy, error, run } = useAction();
  const duplicate = status === "duplicate";
  return (
    <form
      className="flex flex-wrap items-end gap-2"
      onSubmit={async (event) => {
        event.preventDefault();
        const change = {
          tickets,
          status,
          ...(duplicate && { duplicateOf: original.trim().toUpperCase() }),
        };
        if (await run(() => api.update(change))) onDone();
      }}
    >
      <Labelled label={t("admin-new-status")}>
        {(id) => (
          <Select id={id} value={status} onChange={(e) => setStatus(e.target.value as Status)}>
            {STATUSES.map((one) => (
              <option key={one} value={one}>
                {t(`admin-status-${one}`)}
              </option>
            ))}
          </Select>
        )}
      </Labelled>
      {duplicate && (
        <Labelled label={t("admin-original")}>
          {(id) => (
            <Input
              id={id}
              required
              placeholder={t("admin-original-example")}
              value={original}
              onChange={(event) => setOriginal(event.target.value)}
            />
          )}
        </Labelled>
      )}
      <Button type="submit" variant="primary" disabled={busy}>
        {t("admin-apply")}
      </Button>
      <Refusal error={error} />
    </form>
  );
}
