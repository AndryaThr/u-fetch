import { useEffect, useState } from "react";
import type { TeamState } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Field, Input } from "../ui/field";

/** Secrets d'équipe chiffrés avec age : clé publique, destinataires, fichiers. */
export function TeamPanel({
  collectionId,
  run,
}: {
  collectionId: string;
  run(action: () => Promise<unknown>): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [team, setTeam] = useState<TeamState>();
  const [name, setName] = useState("");
  const [publicKey, setPublicKey] = useState("");
  useEffect(() => {
    let live = true;
    transport.teamState(collectionId).then(
      (state) => live && setTeam(state),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [transport, collectionId]);
  if (!team) {
    return (
      <p role="status" className="text-fg-muted">
        {t("variables-loading")}
      </p>
    );
  }
  return (
    <div className="flex max-w-2xl flex-col gap-3">
      <h2 className="font-semibold">{t("team-title")}</h2>
      <p className="text-fg-muted">{t("team-hint")}</p>
      <p>{t("team-public-key-hint")}</p>
      <code className="rounded-md border border-border p-2 break-all">{team.publicKey}</code>
      <h3 className="font-semibold">{t("team-recipients")}</h3>
      {team.recipients.length === 0 && <p className="text-fg-muted">{t("team-no-recipients")}</p>}
      <ul>
        {team.recipients.map((recipient) => (
          <li
            key={recipient.publicKey}
            className="flex items-center gap-3 border-b border-border py-1"
          >
            <span>{recipient.name}</span>
            <code className="min-w-0 flex-1 truncate text-fg-muted">{recipient.publicKey}</code>
            <Button
              variant="ghost"
              onClick={() =>
                run(async () =>
                  setTeam(await transport.teamRecipientRemove(collectionId, recipient.publicKey)),
                )
              }
            >
              {t("team-remove-recipient")}
            </Button>
          </li>
        ))}
      </ul>
      <form
        className="flex flex-col gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          run(async () => {
            setTeam(await transport.teamRecipientAdd(collectionId, name.trim(), publicKey.trim()));
            setName("");
            setPublicKey("");
          });
        }}
      >
        <Field label={t("team-recipient-name")}>
          <Input value={name} onChange={(e) => setName(e.target.value)} />
        </Field>
        <Field label={t("team-recipient-key")}>
          <Input
            placeholder={t("team-recipient-key-placeholder")}
            value={publicKey}
            onChange={(e) => setPublicKey(e.target.value)}
          />
        </Field>
        <Button type="submit" className="self-start" disabled={!name.trim() || !publicKey.trim()}>
          {t("team-add-recipient")}
        </Button>
      </form>
      <h3 className="font-semibold">{t("team-files")}</h3>
      {team.files.length === 0 && <p className="text-fg-muted">{t("team-no-files")}</p>}
      <ul>
        {team.files.map((file) => (
          <li key={file}>
            <code>{file}</code>
          </li>
        ))}
      </ul>
    </div>
  );
}
