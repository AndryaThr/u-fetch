import { Button } from "@u-fetch/ui/ui/button";
import { Dialog, DialogActions } from "@u-fetch/ui/ui/dialog";
import { Icon } from "@u-fetch/ui/icons";
import { Input } from "@u-fetch/ui/ui/field";
import { useId, useState, type ReactNode } from "react";
import type { ApiError } from "./api";
import { useAction, useAdmin, useErrorText, useFormats } from "./context";

export function Refusal({ error }: { error?: ApiError }) {
  const text = useErrorText();
  if (!error) return null;
  return (
    <p role="alert" className="flex items-center gap-2 text-danger">
      <Icon name="status.error" />
      {text(error)}
    </p>
  );
}

/** Libellé au-dessus d'un champ. */
export function Labelled({
  label,
  className = "",
  children,
}: {
  label: string;
  className?: string;
  children(id: string): ReactNode;
}) {
  const id = useId();
  return (
    <div className={`flex flex-col gap-1 ${className}`}>
      <label htmlFor={id} className="text-fg-muted">
        {label}
      </label>
      {children(id)}
    </div>
  );
}

/** Action sensible : le mot de passe est redemandé. */
export function PasswordDialog({
  title,
  confirm,
  danger = false,
  onConfirm,
  onClose,
  children,
}: {
  title: string;
  confirm: string;
  danger?: boolean;
  onConfirm(password: string): Promise<unknown>;
  onClose(): void;
  children: ReactNode;
}) {
  const { t } = useAdmin().i18n;
  const [password, setPassword] = useState("");
  const { busy, error, run } = useAction();
  return (
    <Dialog title={title} onClose={onClose}>
      <form
        className="flex flex-col gap-3"
        onSubmit={async (event) => {
          event.preventDefault();
          if (await run(() => onConfirm(password))) onClose();
        }}
      >
        <p>{children}</p>
        <Labelled label={t("admin-password")}>
          {(id) => (
            <Input
              id={id}
              type="password"
              autoComplete="current-password"
              required
              autoFocus
              value={password}
              onChange={(event) => setPassword(event.target.value)}
            />
          )}
        </Labelled>
        <Refusal error={error} />
        <DialogActions>
          <Button onClick={onClose}>{t("admin-cancel")}</Button>
          <Button type="submit" variant={danger ? "danger" : "primary"} disabled={busy}>
            {confirm}
          </Button>
        </DialogActions>
      </form>
    </Dialog>
  );
}

export function Pager({
  page,
  size,
  total,
  onPage,
}: {
  page: number;
  size: number;
  total: number;
  onPage(page: number): void;
}) {
  const { t } = useAdmin().i18n;
  const { number } = useFormats();
  const pages = Math.max(1, Math.ceil(total / size));
  if (pages === 1) return null;
  return (
    <nav aria-label={t("admin-pages")} className="flex items-center gap-3">
      <Button disabled={page === 0} onClick={() => onPage(page - 1)}>
        {t("admin-previous")}
      </Button>
      <span className="text-fg-muted tabular-nums">
        {t("admin-page", { page: number(page + 1), pages: number(pages) })}
      </span>
      <Button disabled={page + 1 >= pages} onClick={() => onPage(page + 1)}>
        {t("admin-next")}
      </Button>
    </nav>
  );
}

/** Tableau qui défile dans sa zone sur un petit écran. */
export function Table({
  label,
  columns,
  numbers = [],
  children,
}: {
  label: string;
  columns: readonly ReactNode[];
  /** Rangs des colonnes de nombres, alignées à droite. */
  numbers?: readonly number[];
  children: ReactNode;
}) {
  return (
    <div role="region" aria-label={label} tabIndex={0} className="overflow-x-auto">
      <table className="w-full">
        <thead>
          <tr className="border-b border-border text-left text-fg-muted">
            {columns.map((title, index) => (
              <th
                key={index}
                scope="col"
                className={`px-2 py-1.5 font-semibold whitespace-nowrap ${numbers.includes(index) ? "text-right" : ""}`}
              >
                {title}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>{children}</tbody>
      </table>
    </div>
  );
}

export const Card = ({ title, children }: { title: string; children: ReactNode }) => (
  <section className="flex min-w-0 flex-col gap-3 rounded-md border border-border bg-bg p-4">
    <h2 className="font-semibold">{title}</h2>
    {children}
  </section>
);
