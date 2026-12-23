import { useEffect, useId, useState } from "react";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "../ui/button";
import { Field, Input, Select } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { NumberField, ParsedInput } from "./fields";
import {
  outputFormat,
  OUTPUT_FORMATS,
  OUTPUT_MODES,
  PAGINATE_TYPES,
  withFields,
  type OutputDraft,
  type OutputFormat,
  type OutputMode,
  type PaginateDraft,
  type PaginateType,
  type StepDraft,
} from "./model";

/** Exemples de syntaxe, identiques dans toutes les langues. */
const EXAMPLE = {
  items: "$.items[*]",
  cursor: "$.meta.next_cursor",
  url: "$.links.next",
  connection: "$.data.products",
  variable: "after",
  file: "exports/list.csv",
  columns: "id, category.name",
};

type PaginatePatch = Partial<PaginateDraft>;
type OutputPatch = Partial<OutputDraft>;

/** Point de départ d'un type ; un maximum borne ce que rien d'autre n'arrête. */
const START: Record<PaginateType, PaginateDraft> = {
  page: { type: "page", param: "page", maxPages: 100 },
  offset: { type: "offset", param: "offset", limitParam: "limit", limit: 100, maxPages: 100 },
  cursor: { type: "cursor", param: "cursor", nextFrom: "" },
  "link-header": { type: "link-header" },
  "next-url": { type: "next-url", nextFrom: "" },
  relay: { type: "relay", connection: "" },
};

/** Éléments à cumuler, pages à parcourir et fichiers à écrire d'une étape. */
export function CollectFields({
  collectionId,
  step,
  patch,
}: {
  collectionId: string;
  step: StepDraft;
  patch(fields: Partial<StepDraft>): void;
}) {
  const { t } = useApp().i18n;
  const outputs = (
    <OutputsFields
      collectionId={collectionId}
      hint={t("automation-outputs-step-hint")}
      outputs={step.outputs}
      suggested={
        step.group ? "" : step.collect ? `steps.${step.id}.collected` : `steps.${step.id}.body`
      }
      paged={!!step.paginate}
      onChange={(list) => patch({ outputs: list })}
    />
  );
  if (step.group) return <div className="p-3">{outputs}</div>;
  return (
    <div className="flex flex-col gap-6 p-3">
      <section className="flex max-w-2xl flex-col gap-2">
        <Field label={t("automation-loop-collect")}>
          <Input
            className="font-editor"
            spellCheck={false}
            placeholder={EXAMPLE.items}
            value={step.collect ?? ""}
            onChange={(e) => patch({ collect: e.target.value || undefined })}
          />
        </Field>
        {step.collect && (
          <p className="text-fg-muted">{t("automation-loop-collect-hint", { step: step.id })}</p>
        )}
        <PaginateFields step={step} patch={patch} />
      </section>
      {outputs}
    </div>
  );
}

function PaginateFields({
  step,
  patch,
}: {
  step: StepDraft;
  patch(fields: Partial<StepDraft>): void;
}) {
  const { t } = useApp().i18n;
  const { paginate } = step;
  const type = paginate?.type;
  const set = (fields: PaginatePatch) =>
    patch({ paginate: paginate && withFields(paginate, fields) });
  const change = (next: string) => {
    if (!next) return patch({ paginate: undefined });
    // L'arrêt choisi reste d'un type à l'autre.
    const { stopWhen, maxPages = START[next as PaginateType].maxPages } = paginate ?? {};
    patch({ paginate: withFields(START[next as PaginateType], { stopWhen, maxPages }) });
  };
  const number = (key: "start" | "step" | "limit" | "maxPages", placeholder?: string) => (
    <NumberField
      label={t(`automation-paginate-${key}`)}
      placeholder={placeholder}
      value={paginate?.[key]}
      onChange={(value) => set({ [key]: value })}
    />
  );
  const text = (key: "param" | "limitParam") => (
    <Field label={t(`automation-paginate-${key}`)}>
      <Input
        spellCheck={false}
        value={paginate?.[key] ?? ""}
        onChange={(e) => set({ [key]: e.target.value || (key === "limitParam" ? undefined : "") })}
      />
    </Field>
  );
  const next = paginate?.nextFrom;
  return (
    <>
      <Field label={t("automation-paginate")}>
        <Select value={type ?? ""} onChange={(e) => change(e.target.value)}>
          <option value="">{t("automation-loop-none")}</option>
          {PAGINATE_TYPES.map((name) => (
            <option key={name} value={name}>
              {t(`automation-paginate-${name}`)}
            </option>
          ))}
        </Select>
      </Field>
      {(type === "page" || type === "offset" || type === "cursor") && text("param")}
      {(type === "page" || type === "offset") && number("start", type === "page" ? "1" : "0")}
      {type === "page" && number("step", "1")}
      {(type === "page" || type === "offset") && (
        <>
          {number("limit", t("automation-none"))}
          {text("limitParam")}
        </>
      )}
      {(type === "cursor" || type === "next-url") &&
        (typeof next === "object" ? (
          <p className="text-fg-muted">{t("automation-paginate-custom", { from: next.from })}</p>
        ) : (
          <Field label={t(`automation-paginate-next-${type}`)}>
            <Input
              className="font-editor"
              spellCheck={false}
              placeholder={type === "cursor" ? EXAMPLE.cursor : EXAMPLE.url}
              value={next ?? ""}
              onChange={(e) => set({ nextFrom: e.target.value })}
            />
          </Field>
        ))}
      {type === "relay" && (
        <>
          <Field label={t("automation-paginate-connection")}>
            <Input
              className="font-editor"
              spellCheck={false}
              placeholder={EXAMPLE.connection}
              value={paginate?.connection ?? ""}
              onChange={(e) => set({ connection: e.target.value })}
            />
          </Field>
          <Field label={t("automation-paginate-variable")}>
            <Input
              className="font-editor"
              spellCheck={false}
              placeholder={EXAMPLE.variable}
              value={paginate?.variable ?? ""}
              onChange={(e) => set({ variable: e.target.value || undefined })}
            />
          </Field>
        </>
      )}
      {type && (
        <>
          <Field label={t("automation-paginate-stopWhen")}>
            <Input
              className="font-editor"
              spellCheck={false}
              placeholder={`{{ steps.${step.id}.page.body.$.last == true }}`}
              value={paginate?.stopWhen ?? ""}
              onChange={(e) => set({ stopWhen: e.target.value || undefined })}
            />
          </Field>
          {number("maxPages", t("automation-none"))}
          <p className="text-fg-muted">{t(`automation-paginate-end-${type}`)}</p>
        </>
      )}
    </>
  );
}

const formatColumns = (columns: string[] | undefined) => columns?.join(", ") ?? "";
const parseColumns = (text: string) => {
  const columns = text
    .split(",")
    .map((name) => name.trim())
    .filter(Boolean);
  return columns.length ? columns : undefined;
};

/** Fichiers écrits par une étape ou par l'automatisation. */
export function OutputsFields({
  collectionId,
  hint,
  outputs = [],
  suggested,
  paged,
  onChange,
}: {
  collectionId: string;
  hint: string;
  outputs?: readonly OutputDraft[];
  /** Valeur proposée pour un nouveau fichier. */
  suggested: string;
  /** Une étape paginée peut écrire un fichier par page. */
  paged: boolean;
  onChange(outputs: OutputDraft[] | undefined): void;
}) {
  const { t } = useApp().i18n;
  return (
    <section className="flex max-w-2xl flex-col gap-2">
      <h2 className="font-semibold">{t("automation-outputs")}</h2>
      <p className="text-fg-muted">{hint}</p>
      {outputs.map((output, index) => (
        <OutputFields
          key={index}
          collectionId={collectionId}
          output={output}
          paged={paged}
          onChange={(next) => onChange(outputs.map((o, i) => (i === index ? next : o)))}
          onRemove={() => {
            const left = outputs.filter((_, i) => i !== index);
            onChange(left.length ? left : undefined);
          }}
        />
      ))}
      <div>
        <Button onClick={() => onChange([...outputs, { from: suggested, file: "" }])}>
          <Icon name="action.new" />
          {t("automation-output-add")}
        </Button>
      </div>
    </section>
  );
}

function OutputFields({
  collectionId,
  output,
  paged,
  onChange,
  onRemove,
}: {
  collectionId: string;
  output: OutputDraft;
  paged: boolean;
  onChange(output: OutputDraft): void;
  onRemove(): void;
}) {
  const { t } = useApp().i18n;
  const set = (fields: OutputPatch) => onChange(withFields(output, fields));
  const format = outputFormat(output);
  const mode = output.mode ?? "overwrite";
  return (
    <fieldset
      aria-label={output.file || t("automation-output-new")}
      className="flex min-w-0 flex-col gap-2 border-b border-border pb-3"
    >
      <Field label={t("automation-output-from")}>
        <Input
          className="font-editor"
          spellCheck={false}
          value={output.from}
          onChange={(e) => set({ from: e.target.value })}
        />
      </Field>
      <Field label={t("automation-output-file")}>
        <Input
          spellCheck={false}
          placeholder={EXAMPLE.file}
          value={output.file}
          onChange={(e) => set({ file: e.target.value })}
        />
      </Field>
      <Tracked collectionId={collectionId} file={output.file} />
      <Field label={t("automation-output-format")}>
        <Select
          value={format ?? ""}
          onChange={(e) => set({ format: (e.target.value || undefined) as OutputFormat })}
        >
          {!format && <option value="">{t("automation-output-format-pick")}</option>}
          {OUTPUT_FORMATS.map((name) => (
            <option key={name} value={name}>
              {t(`automation-output-format-${name}`)}
            </option>
          ))}
        </Select>
      </Field>
      <Field label={t("automation-output-mode")}>
        <Select
          value={mode}
          onChange={(e) =>
            set({
              mode: e.target.value === "overwrite" ? undefined : (e.target.value as OutputMode),
            })
          }
        >
          {OUTPUT_MODES.filter((name) => name !== "append" || format !== "json").map((name) => (
            <option key={name} value={name}>
              {t(`automation-output-mode-${name}`)}
            </option>
          ))}
        </Select>
      </Field>
      {format === "csv" && (
        <>
          <ParsedInput
            label={t("automation-output-columns")}
            placeholder={EXAMPLE.columns}
            value={output.columns}
            format={formatColumns}
            parse={parseColumns}
            onChange={(columns) => set({ columns })}
          />
          <Field label={t("automation-output-separator")}>
            <Select
              value={output.separator ?? ","}
              onChange={(e) =>
                set({ separator: e.target.value === "," ? undefined : e.target.value })
              }
            >
              {/* Un autre caractère, écrit dans le fichier, reste visible. */}
              {[...new Set([",", ";", "\\t", "|", output.separator ?? ","])].map((separator) => (
                <option key={separator} value={separator}>
                  {separator === "\\t" ? t("automation-output-tab") : separator}
                </option>
              ))}
            </Select>
          </Field>
          <Check
            label={t("automation-output-header")}
            checked={output.header !== false}
            onChange={(header) => set({ header: header ? undefined : false })}
          />
        </>
      )}
      {(paged || output.perPage) && (
        <Check
          label={t("automation-output-per-page")}
          checked={output.perPage === true}
          onChange={(perPage) => set({ perPage: perPage || undefined })}
        />
      )}
      <Check
        label={t("automation-output-secrets")}
        checked={output.includeSecrets === true}
        onChange={(includeSecrets) => set({ includeSecrets: includeSecrets || undefined })}
      />
      <div>
        <Button variant="ghost" className="text-danger" onClick={onRemove}>
          <Icon name="action.delete" />
          {t("automation-output-remove")}
        </Button>
      </div>
    </fieldset>
  );
}

function Check({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange(checked: boolean): void;
}) {
  const id = useId();
  return (
    <div className="flex items-center gap-2">
      <input
        id={id}
        type="checkbox"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
      />
      <label htmlFor={id}>{label}</label>
    </div>
  );
}

/** Propose d'ignorer dans git un fichier que la collection suivrait. */
function Tracked({ collectionId, file }: { collectionId: string; file: string }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [tracked, setTracked] = useState(false);
  const [error, setError] = useState<CoreError>();
  useEffect(() => {
    let live = true;
    const timer = setTimeout(() => {
      transport
        .outputTracked(collectionId, file)
        .then((value) => live && setTracked(value))
        .catch(() => live && setTracked(false));
    }, 300);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [transport, collectionId, file]);
  if (!tracked && !error) return null;
  return (
    <div className="flex flex-wrap items-center gap-2 text-warning">
      {t("automation-output-tracked")}
      <Button
        onClick={() => {
          setError(undefined);
          transport
            .outputIgnore(collectionId, file)
            .then(() => setTracked(false))
            .catch((reason: CoreError) => setError(reason));
        }}
      >
        {t("automation-output-ignore")}
      </Button>
      <ErrorText error={error} />
    </div>
  );
}
