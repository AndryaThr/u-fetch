import { useState } from "react";
import type { OAuthTokenInfo } from "../bindings";
import { useApp } from "../context";

/** Ce que l'on sait d'un jeton enregistré ; sa valeur ne quitte jamais le cœur. */
export function TokenDetails({ token }: { token: OAuthTokenInfo }) {
  const { i18n, language } = useApp();
  const { t } = i18n;
  const [now] = useState(Date.now);
  const { expiresAt, scope, renewable, claims } = token;
  let expiry = t("tokens-no-expiry");
  if (typeof expiresAt === "number") {
    const date = new Date(expiresAt).toLocaleString(language);
    const expired = expiresAt <= now;
    expiry = expired ? t("tokens-expired", { date }) : t("tokens-expires", { date });
  }
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <p>{expiry}</p>
      {scope && <p className="text-fg-muted">{t("tokens-scope", { scope })}</p>}
      {renewable && <p className="text-fg-muted">{t("tokens-renewable")}</p>}
      {claims && (
        <details>
          <summary className="cursor-pointer">{t("tokens-claims")}</summary>
          <pre
            className="max-h-60 overflow-auto border border-border p-2 font-mono"
            // Défilement au clavier.
            tabIndex={0}
            role="region"
            aria-label={t("tokens-claims")}
          >
            {claims}
          </pre>
        </details>
      )}
    </div>
  );
}
