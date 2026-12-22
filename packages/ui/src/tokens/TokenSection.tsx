import { useEffect, useRef, useState } from "react";
import type { EffectiveAuth, OAuthProgress, OAuthTokenInfo } from "../bindings";
import { useApp } from "../context";
import type { AnyRequestDraft } from "../request/model";
import { Button } from "../ui/button";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";
import { TokenDetails } from "./TokenDetails";

/** Jeton OAuth 2 de la requête : l'obtenir, suivre la connexion, le révoquer ou l'oublier. */
export function TokenSection({
  collectionId,
  path,
  draft,
  auth,
}: {
  collectionId: string;
  path: string;
  draft: AnyRequestDraft;
  /** Auth appliquée, au besoin héritée d'un dossier. */
  auth: EffectiveAuth;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { busy, error, run } = useTask();
  const [token, setToken] = useState<OAuthTokenInfo | null>(null);
  const [progress, setProgress] = useState<OAuthProgress>();
  const pending = useRef(false);

  // `auth` est relu par le cœur à chaque modification du brouillon.
  useEffect(() => {
    let live = true;
    transport
      .oauthTokenStatus(collectionId, path, draft)
      // Configuration incomplète : l'erreur attendra que l'on demande un jeton.
      .catch(() => null)
      .then((value) => live && setToken(value));
    return () => {
      live = false;
    };
    // oxlint-disable-next-line react-hooks/exhaustive-deps
  }, [transport, collectionId, path, auth]);

  // Quitter l'écran abandonne la connexion en attente.
  useEffect(
    () => () => {
      if (pending.current) void transport.oauthTokenCancel();
    },
    [transport],
  );

  const obtain = () =>
    run(async () => {
      pending.current = true;
      try {
        const page = { done: t("tokens-page-done"), failed: t("tokens-page-failed") };
        setToken(
          await transport.oauthTokenObtain(collectionId, path, draft, page, (step) =>
            setProgress(step),
          ),
        );
      } finally {
        pending.current = false;
        setProgress(undefined);
      }
    });
  const forget = (action: (key: string) => Promise<unknown>) =>
    run(async () => {
      if (!token) return;
      await action(token.key);
      setToken(null);
    });

  const config = (auth.config ?? {}) as Record<string, unknown>;
  if (config.accessToken || config.token) {
    return (
      <Section title={t("tokens-section")}>
        <p className="text-fg-muted">{t("tokens-fixed")}</p>
      </Section>
    );
  }
  return (
    <Section title={t("tokens-section")}>
      {token ? (
        <TokenDetails key={`${token.key}${token.expiresAt}`} token={token} />
      ) : (
        <p className="text-fg-muted">{t("tokens-none")}</p>
      )}
      <div role="status" className="empty:hidden">
        {progress?.step === "browser" && <p>{t("tokens-waiting")}</p>}
        {progress?.step === "device" && (
          <p>
            {t("tokens-device", { url: progress.url })}{" "}
            <strong className="font-mono select-all">{progress.userCode}</strong>
          </p>
        )}
      </div>
      <ErrorText error={error?.code === "oauth-cancelled" ? undefined : error} />
      <div className="flex flex-wrap gap-2">
        <Button variant="primary" disabled={busy} onClick={() => void obtain()}>
          {t(token ? "tokens-obtain-again" : "tokens-obtain")}
        </Button>
        {progress && (
          <Button onClick={() => void transport.oauthTokenCancel()}>{t("tokens-cancel")}</Button>
        )}
        {token && Boolean(config.revocationUrl) && (
          <Button
            disabled={busy}
            onClick={() => void forget((key) => transport.oauthTokenRevoke(collectionId, key))}
          >
            {t("tokens-revoke")}
          </Button>
        )}
        {token && (
          <Button
            disabled={busy}
            onClick={() => void forget((key) => transport.oauthTokenDelete(collectionId, key))}
          >
            {t("tokens-delete")}
          </Button>
        )}
      </div>
    </Section>
  );
}

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="flex flex-col gap-2 border-t border-border pt-3">
      <h2 className="font-semibold">{title}</h2>
      {children}
    </section>
  );
}
