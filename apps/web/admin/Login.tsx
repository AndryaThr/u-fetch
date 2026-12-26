import { Button } from "@u-fetch/ui/ui/button";
import { Input } from "@u-fetch/ui/ui/field";
import { useState } from "react";
import { useAction, useAdmin } from "./context";
import { Labelled, Refusal } from "./parts";

export function Login({ onOpen }: { onOpen(): void }) {
  const { api, i18n } = useAdmin();
  const { t } = i18n;
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [code, setCode] = useState("");
  const { busy, error, run } = useAction();
  return (
    <main className="flex h-full items-center justify-center p-4">
      <form
        className="flex w-full max-w-sm flex-col gap-3 rounded-md border border-border bg-bg p-6 shadow-raised"
        onSubmit={async (event) => {
          event.preventDefault();
          if (await run(() => api.login(email, password, code))) onOpen();
          else setCode("");
        }}
      >
        <h1 className="text-[1.3em] font-semibold">{t("admin-title")}</h1>
        <Labelled label={t("admin-email")}>
          {(id) => (
            <Input
              id={id}
              type="email"
              autoComplete="username"
              required
              autoFocus
              value={email}
              onChange={(event) => setEmail(event.target.value)}
            />
          )}
        </Labelled>
        <Labelled label={t("admin-password")}>
          {(id) => (
            <Input
              id={id}
              type="password"
              autoComplete="current-password"
              required
              value={password}
              onChange={(event) => setPassword(event.target.value)}
            />
          )}
        </Labelled>
        <Labelled label={t("admin-code")}>
          {(id) => (
            <Input
              id={id}
              autoComplete="one-time-code"
              value={code}
              onChange={(event) => setCode(event.target.value)}
            />
          )}
        </Labelled>
        <Refusal error={error} />
        <Button type="submit" variant="primary" disabled={busy}>
          {t("admin-login")}
        </Button>
      </form>
    </main>
  );
}
