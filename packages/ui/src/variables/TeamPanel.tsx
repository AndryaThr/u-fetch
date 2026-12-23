import { useEffect, useState } from "react";
import type { EnvironmentView, TeamState } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { Field, Input, Select } from "../ui/field";
import { SecretInput } from "./SecretPromptDialog";

/** Chemin du fichier chiffré correspondant à un environnement. */
function secretFile(environmentPath: string): string {
  return environmentPath.endsWith(".yaml")
    ? `${environmentPath.slice(0, -5)}.secrets.age`
    : `${environmentPath}.secrets.age`;
}

/** Secrets d'équipe chiffrés avec age : clé publique, destinataires, fichiers, valeurs. */
export function TeamPanel({
  collectionId,
  environments,
  run,
  reload,
}: {
  collectionId: string;
  environments: readonly EnvironmentView[];
  run(action: () => Promise<unknown>): void;
  /** Relit les environnements après un enregistrement (état « défini »). */
  reload(): Promise<void>;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [team, setTeam] = useState<TeamState>();
  const [name, setName] = useState("");
  const [publicKey, setPublicKey] = useState("");
  const [chosen, setChosen] = useState<string>();
  const [draft, setDraft] = useState<Record<string, string>>({});
  const [notice, setNotice] = useState<string>();
  const [removing, setRemoving] = useState<string>();
  const [revision, setRevision] = useState(0);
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
  const withSecrets = environments.filter((environment) =>
    environment.variables.some((variable) => variable.secret),
  );
  const environment =
    withSecrets.find((candidate) => candidate.id === chosen) ??
    withSecrets.find((candidate) => candidate.active) ??
    withSecrets[0];
  if (!team) {
    return (
      <p role="status" className="text-fg-muted">
        {t("variables-loading")}
      </p>
    );
  }
  const hasTeamFile = environment ? team.files.includes(secretFile(environment.path)) : false;
  const known = new Set(
    environment?.variables.filter((variable) => variable.secret).map((variable) => variable.name),
  );
  const pending = Object.entries(draft).filter(
    ([variable, value]) => value !== "" && known.has(variable),
  );
  const selectEnvironment = (id: string) => {
    setChosen(id);
    setDraft({});
    setNotice(undefined);
    setRemoving(undefined);
    setRevision((value) => value + 1);
  };
  const save = () => {
    if (!environment || pending.length === 0) return;
    const target = environment;
    run(async () => {
      let next = team;
      for (const [variable, value] of pending) {
        next = await transport.teamSecretSet(collectionId, target.path, variable, value);
        setTeam(next);
        setDraft((current) => {
          const copy = { ...current };
          delete copy[variable];
          return copy;
        });
      }
      setRevision((value) => value + 1);
      setNotice(t("team-secrets-saved", { environment: target.name }));
      await reload();
    });
  };
  const remove = (variable: string) => {
    if (!environment) return;
    const target = environment;
    run(async () => {
      setTeam(await transport.teamSecretSet(collectionId, target.path, variable, null));
      setRemoving(undefined);
      setDraft((current) => {
        const copy = { ...current };
        delete copy[variable];
        return copy;
      });
      setRevision((value) => value + 1);
      setNotice(t("team-secret-removed", { name: variable, environment: target.name }));
      await reload();
    });
  };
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
      <h3 className="font-semibold">{t("team-edit-values")}</h3>
      {environments.length > 0 && withSecrets.length > 0 ? (
        <>
          <p className="text-fg-muted">{t("team-edit-hint")}</p>
          <Field label={t("variables-environment")}>
            <Select
              value={environment?.id ?? ""}
              onChange={(e) => selectEnvironment(e.target.value)}
            >
              {withSecrets.map((candidate) => (
                <option key={candidate.id} value={candidate.id}>
                  {candidate.name}
                </option>
              ))}
            </Select>
          </Field>
          <form
            className="flex flex-col gap-3"
            onSubmit={(e) => {
              e.preventDefault();
              save();
            }}
          >
            {environment?.variables
              .filter((variable) => variable.secret)
              .map((variable) => (
                <div
                  key={`${environment.id}:${variable.name}:${revision}`}
                  className="flex flex-col gap-1 border-b border-border pb-2"
                >
                  <div className="flex items-baseline gap-2">
                    <span className="font-medium">{variable.name}</span>
                    <span className="text-fg-muted">
                      {t(
                        variable.defined ? "variables-secret-defined" : "variables-secret-missing",
                      )}
                    </span>
                  </div>
                  <div className="flex min-w-0 items-center gap-2">
                    <div className="min-w-0 flex-1">
                      <SecretInput
                        label={t("team-secret-value-label", { name: variable.name })}
                        value={draft[variable.name] ?? ""}
                        onChange={(value) => {
                          setNotice(undefined);
                          setDraft((current) => ({ ...current, [variable.name]: value }));
                        }}
                      />
                    </div>
                    {hasTeamFile && (
                      <Button
                        variant="ghost"
                        aria-label={t("team-remove-secret-label", { name: variable.name })}
                        onClick={() => setRemoving(variable.name)}
                      >
                        {t("team-remove-secret")}
                      </Button>
                    )}
                  </div>
                </div>
              ))}
            <Button
              type="submit"
              variant="primary"
              className="self-start"
              disabled={pending.length === 0}
            >
              {t("team-save-secrets")}
            </Button>
          </form>
        </>
      ) : (
        <p className="text-fg-muted">{t("team-no-secret-variables")}</p>
      )}
      {notice && (
        <p role="status" className="text-fg-muted">
          {notice}
        </p>
      )}
      <h3 className="font-semibold">{t("team-files")}</h3>
      {team.files.length === 0 && <p className="text-fg-muted">{t("team-no-files")}</p>}
      <ul>
        {team.files.map((file) => (
          <li key={file}>
            <code>{file}</code>
          </li>
        ))}
      </ul>
      {removing && environment && (
        <Dialog title={t("team-remove-secret-title")} onClose={() => setRemoving(undefined)}>
          <p>
            {t("team-remove-secret-confirm", {
              name: removing,
              environment: environment.name,
            })}
          </p>
          <DialogActions>
            <Button onClick={() => setRemoving(undefined)}>{t("collection-cancel")}</Button>
            <Button variant="danger" onClick={() => remove(removing)}>
              {t("team-remove-secret-title")}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </div>
  );
}
