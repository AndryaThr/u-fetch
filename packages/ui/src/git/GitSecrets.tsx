import { useState } from "react";
import type { Finding } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Input } from "../ui/field";
import type { GitPanelProps } from "./GitShared";

/** Secrets détectés dans l’index avant commit : autoriser ou convertir en variable secrète (plan 38). */
export function GitSecrets({ collectionId, snapshot, busy, act }: GitPanelProps) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [secretEnv, setSecretEnv] = useState("");
  const [secretName, setSecretName] = useState("");
  const [converted, setConverted] = useState<string>();
  const scan = snapshot.scan;
  const environments = snapshot.environments.environments;
  const chosenEnv =
    secretEnv ||
    environments.find((environment) => environment.active)?.id ||
    environments[0]?.id ||
    "";
  const allowFinding = (finding: Finding) =>
    act(() => transport.secretScanAllow(collectionId, finding.fingerprint, true));
  /** Déplace la valeur dans le trousseau et la remplace par {{nom}} dans le fichier. */
  const convertFinding = (finding: Finding) =>
    act(async () => {
      const result = await transport.secretConvert(
        collectionId,
        finding,
        chosenEnv,
        secretName.trim() || null,
      );
      setConverted(result.name);
      setSecretName("");
    });
  return (
    <section
      aria-label={t("git-secrets")}
      className="flex max-h-72 shrink-0 flex-col gap-2 overflow-auto border-t border-border pt-3"
    >
      <h3 className="font-semibold">{t("git-secrets")}</h3>
      {scan.findings.length === 0 ? (
        <p className="text-fg-muted">{t("git-secrets-none")}</p>
      ) : (
        <>
          <p role="status" className="text-warning">
            {t("git-secrets-found", { count: scan.findings.length })}
          </p>
          <p className="text-fg-muted">{t("git-secrets-hint")}</p>
          <ul className="flex flex-col gap-2">
            {scan.findings.map((finding) => (
              <li
                key={`${finding.path}:${finding.line}:${finding.column}:${finding.rule}`}
                className="flex flex-col gap-1 rounded-sm border border-border p-2"
              >
                <span className="break-all font-mono text-xs">
                  {`${finding.path}:${finding.line}:${finding.column}`}
                </span>
                <span>{t(`scan-rule-${finding.rule}`)}</span>
                <span
                  className="truncate font-mono text-xs text-fg-muted"
                  title={finding.fingerprint}
                >
                  {finding.fingerprint}
                </span>
                <div className="flex flex-wrap gap-1">
                  <Button
                    variant="ghost"
                    disabled={busy}
                    onClick={() => allowFinding(finding)}
                  >
                    {t("git-secrets-allow")}
                  </Button>
                  <Button
                    variant="ghost"
                    disabled={busy || !chosenEnv}
                    onClick={() => convertFinding(finding)}
                  >
                    {t("git-secrets-convert")}
                  </Button>
                </div>
              </li>
            ))}
          </ul>
          {environments.length > 0 ? (
            <>
              <label className="flex flex-col gap-1">
                {t("git-secrets-environment")}
                <select
                  className="rounded-sm border border-border bg-bg px-2 py-1"
                  value={chosenEnv}
                  onChange={(event) => setSecretEnv(event.target.value)}
                >
                  {environments.map((environment) => (
                    <option key={environment.id} value={environment.id}>
                      {environment.name}
                    </option>
                  ))}
                </select>
              </label>
              <Input
                aria-label={t("git-secrets-name")}
                placeholder={t("git-secrets-name")}
                value={secretName}
                onChange={(event) => setSecretName(event.target.value)}
              />
            </>
          ) : (
            <p className="text-fg-muted">{t("git-secrets-no-environment")}</p>
          )}
        </>
      )}
      {converted && <p role="status">{t("git-secrets-converted", { name: converted })}</p>}
    </section>
  );
}
