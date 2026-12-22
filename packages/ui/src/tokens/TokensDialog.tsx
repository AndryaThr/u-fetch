import { useCallback, useEffect, useState } from "react";
import type { OAuthTokenInfo } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { ErrorText } from "../ui/notice";
import { useTask } from "../ui/useTask";
import { TokenDetails } from "./TokenDetails";

/** Jetons OAuth 2 enregistrés pour la collection (plan 28). */
export function TokensDialog({ collectionId, onClose }: { collectionId: string; onClose(): void }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const { busy, error, setError, run } = useTask();
  const [tokens, setTokens] = useState<readonly OAuthTokenInfo[]>();
  const load = useCallback(
    () => transport.oauthTokensList(collectionId).then(setTokens, setError),
    [transport, collectionId, setError],
  );
  useEffect(() => void load(), [load]);
  const change = (action: () => Promise<unknown>) =>
    void run(async () => {
      await action();
      await load();
    });

  return (
    <Dialog
      title={t("tokens-title")}
      className="top-[6vh] max-h-[86vh] w-[min(720px,94vw)] overflow-auto"
      onClose={onClose}
    >
      <p className="text-fg-muted">{t("tokens-hint")}</p>
      <ErrorText error={error} />
      {tokens?.length === 0 && <p>{t("tokens-empty")}</p>}
      {!!tokens?.length && (
        <ul className="flex flex-col border-t border-border">
          {tokens.map((token) => {
            const source = token.path ?? t("tokens-orphan");
            return (
              <li key={token.key} className="flex flex-col gap-2 border-b border-border py-3">
                <h3 className="font-semibold break-all">{source}</h3>
                <TokenDetails token={token} />
                <div className="flex flex-wrap gap-2">
                  {token.path !== null && (
                    <Button
                      disabled={busy}
                      aria-label={`${t("tokens-revoke")} ${source}`}
                      onClick={() =>
                        change(() => transport.oauthTokenRevoke(collectionId, token.key))
                      }
                    >
                      {t("tokens-revoke")}
                    </Button>
                  )}
                  <Button
                    disabled={busy}
                    aria-label={`${t("tokens-delete")} ${source}`}
                    onClick={() =>
                      change(() => transport.oauthTokenDelete(collectionId, token.key))
                    }
                  >
                    {t("tokens-delete")}
                  </Button>
                </div>
              </li>
            );
          })}
        </ul>
      )}
      <DialogActions>
        <Button onClick={onClose}>{t("tokens-close")}</Button>
      </DialogActions>
    </Dialog>
  );
}
