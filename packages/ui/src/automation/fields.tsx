import { useState, type ReactNode } from "react";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Field, Input, Select } from "../ui/field";
import { DataTable } from "../ui/table";
import {
  compact,
  formatDelay,
  parseDelay,
  parseStatuses,
  same,
  type DelayDraft,
  type OnError,
  type TimingDraft,
} from "./model";

/**
 * Brouillon local d'une valeur dont l'écriture normalise la saisie (lignes sans
 * nom, nombres incomplets) : il n'est remplacé que si `value` change ailleurs.
 */
export function useLocal<L, V>(value: V, toLocal: (value: V) => L, toValue: (local: L) => V) {
  const [local, setLocal] = useState(() => toLocal(value));
  const [seen, setSeen] = useState(value);
  if (value !== seen) {
    setSeen(value);
    if (!same(toValue(local) ?? null, value ?? null)) setLocal(toLocal(value));
  }
  return [local, setLocal] as const;
}

/** Texte lu à chaque frappe ; `parse` rend `undefined` si la saisie est incomplète. */
export function ParsedInput<V>({
  label,
  value,
  format,
  parse,
  placeholder,
  onChange,
}: {
  label: string;
  value: V | undefined;
  format(value: V | undefined): string;
  parse(text: string): V | undefined;
  placeholder?: string;
  onChange(value: V | undefined): void;
}) {
  const [text, setText] = useLocal(value, format, parse);
  return (
    <Field label={label}>
      <Input
        placeholder={placeholder}
        value={text}
        aria-invalid={text.trim() !== "" && parse(text) === undefined}
        className="aria-invalid:border-danger"
        onChange={(e) => {
          setText(e.target.value);
          onChange(parse(e.target.value));
        }}
      />
    </Field>
  );
}

const formatNumber = (value: number | undefined) => value?.toString() ?? "";

/** Nombre positif ; vide : valeur absente. */
export function NumberField({
  label,
  value,
  placeholder,
  decimal = false,
  onChange,
}: {
  label: string;
  value: number | undefined;
  placeholder?: string;
  decimal?: boolean;
  onChange(value: number | undefined): void;
}) {
  const pattern = decimal ? /^\s*\d+(\.\d+)?\s*$/ : /^\s*\d+\s*$/;
  return (
    <ParsedInput
      label={label}
      value={value}
      placeholder={placeholder}
      format={formatNumber}
      parse={(text) => (pattern.test(text) ? Number(text) : undefined)}
      onChange={onChange}
    />
  );
}

export function StatusesField(props: {
  label: string;
  value: number[] | undefined;
  placeholder?: string;
  onChange(value: number[] | undefined): void;
}) {
  return <ParsedInput format={(list) => list?.join(", ") ?? ""} parse={parseStatuses} {...props} />;
}

export function DelayField(props: {
  label: string;
  value: DelayDraft | undefined;
  placeholder?: string;
  onChange(value: DelayDraft | undefined): void;
}) {
  return <ParsedInput format={formatDelay} parse={parseDelay} {...props} />;
}

/** Délais, timeouts et débit, d'une étape ou par défaut. */
export function TimingFields({
  value,
  defaults,
  onChange,
}: {
  value: TimingDraft;
  /** Valeurs par défaut de l'automatisation, montrées en filigrane. */
  defaults?: TimingDraft;
  onChange(patch: Partial<TimingDraft>): void;
}) {
  const { t } = useApp().i18n;
  const none = t("automation-none");
  const rate = value.rateLimit;
  const setRate = (patch: Partial<NonNullable<TimingDraft["rateLimit"]>>) => {
    const next = compact({ ...rate, ...patch });
    onChange({ rateLimit: next && { requests: 10, perSeconds: 60, ...next } });
  };
  return (
    <>
      <DelayField
        label={t("automation-delay")}
        placeholder={formatDelay(defaults?.delayMs) || none}
        value={value.delayMs}
        onChange={(delayMs) => onChange({ delayMs })}
      />
      <NumberField
        label={t("automation-timeout")}
        placeholder={defaults?.timeoutMs?.toString() ?? t("request-settings-inherit")}
        value={value.timeoutMs}
        onChange={(timeoutMs) => onChange({ timeoutMs })}
      />
      <NumberField
        label={t("automation-connect-timeout")}
        placeholder={defaults?.connectTimeoutMs?.toString() ?? t("request-settings-inherit")}
        value={value.connectTimeoutMs}
        onChange={(connectTimeoutMs) => onChange({ connectTimeoutMs })}
      />
      <NumberField
        label={t("automation-rate-requests")}
        placeholder={defaults?.rateLimit?.requests.toString() ?? none}
        value={rate?.requests}
        onChange={(requests) =>
          requests === undefined ? onChange({ rateLimit: undefined }) : setRate({ requests })
        }
      />
      <NumberField
        decimal
        label={t("automation-rate-seconds")}
        placeholder={defaults?.rateLimit?.perSeconds.toString() ?? none}
        value={rate?.perSeconds}
        onChange={(perSeconds) =>
          perSeconds === undefined ? onChange({ rateLimit: undefined }) : setRate({ perSeconds })
        }
      />
    </>
  );
}

/** Suite à donner à un échec ; `inherited` : valeur par défaut de l'automatisation. */
export function OnErrorField({
  value,
  inherited,
  onChange,
}: {
  value: OnError | undefined;
  inherited?: OnError;
  onChange(value: OnError | undefined): void;
}) {
  const { t } = useApp().i18n;
  return (
    <Field label={t("automation-on-error")}>
      <Select
        value={value ?? ""}
        onChange={(e) => onChange((e.target.value || undefined) as OnError | undefined)}
      >
        <option value="">
          {t("automation-on-error-default", {
            value: t(`automation-on-error-${inherited ?? "stop"}`),
          })}
        </option>
        <option value="stop">{t("automation-on-error-stop")}</option>
        <option value="continue">{t("automation-on-error-continue")}</option>
      </Select>
    </Field>
  );
}

export const cellInput =
  "h-row w-full min-w-0 rounded-sm border border-transparent bg-transparent px-2 placeholder:text-fg-muted hover:border-border";

/**
 * Lignes nommées éditables. La dernière, vide, sert à ajouter ; retirer une
 * ligne passe par son bouton.
 */
export function RowsTable<T extends { name: string }>({
  label,
  columns,
  rows,
  blank,
  onChange,
  children,
}: {
  label: string;
  /** Clés de traduction des titres, sans celle du bouton de retrait. */
  columns: readonly string[];
  rows: readonly T[];
  blank: T;
  onChange(rows: T[]): void;
  /** Cellules d'une ligne ; `real` est faux pour la ligne d'ajout. */
  children(row: T, update: (patch: Partial<T>) => void, real: boolean): ReactNode;
}) {
  const { t } = useApp().i18n;
  return (
    <DataTable label={label} columns={[...columns, "request-kv-remove-column"]}>
      {[...rows, blank].map((row, index) => {
        const real = index < rows.length;
        const update = (patch: Partial<T>) =>
          onChange(
            real
              ? rows.map((r, i) => (i === index ? { ...r, ...patch } : r))
              : [...rows, { ...blank, ...patch }],
          );
        return (
          <tr key={index} className="group border-b border-border">
            {children(row, update, real)}
            <td className="w-8 text-center">
              {real && (
                <button
                  type="button"
                  className="inline-flex size-6 cursor-pointer items-center justify-center rounded-sm text-fg-muted opacity-0 group-hover:opacity-100 hover:text-danger focus-visible:opacity-100"
                  aria-label={t("request-kv-remove")}
                  title={t("request-kv-remove")}
                  onClick={() => onChange(rows.filter((_, i) => i !== index))}
                >
                  <Icon name="action.delete" className="size-3.5" />
                </button>
              )}
            </td>
          </tr>
        );
      })}
    </DataTable>
  );
}
