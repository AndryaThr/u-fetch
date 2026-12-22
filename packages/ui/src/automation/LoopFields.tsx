import { useApp } from "../context";
import { Field, Input, Select } from "../ui/field";
import { DelayField, NumberField, ParsedInput } from "./fields";
import {
  formatList,
  LOOP_MODES,
  loopMode,
  parseList,
  withFields,
  type LoopDraft,
  type LoopError,
  type LoopMode,
  type StepDraft,
} from "./model";

/** Exemples de syntaxe, identiques dans toutes les langues. */
const EXAMPLE = { items: "$.items[*]", list: "fr, en, es", file: "data/clients.csv" };
/** Nom de l'élément sans `as`, comme le cœur. */
const DEFAULT_ITEM = "item";

const SOURCES = ["expression", "list", "file"] as const;
type Source = (typeof SOURCES)[number];

const sourceOf = (value: LoopDraft["forEach"]): Source =>
  typeof value === "string" ? "expression" : Array.isArray(value) ? "list" : "file";

const EMPTY: Record<Source, NonNullable<LoopDraft["forEach"]>> = {
  expression: "",
  list: [],
  file: { file: "" },
};

/** Point de départ d'un type ; les autres réglages de la boucle restent. */
const START: Record<LoopMode, LoopPatch> = {
  forEach: { forEach: "", as: DEFAULT_ITEM },
  times: { times: 10 },
  while: { while: "" },
  until: { until: "" },
};

type LoopPatch = Partial<LoopDraft>;

interface LoopFieldsProps {
  step: StepDraft;
  patch(fields: Partial<StepDraft>): void;
}

/** Boucle d'une étape ou d'un groupe : ce qu'elle répète, sa fin et son rythme. */
export function LoopFields({ step, patch }: LoopFieldsProps) {
  const { t } = useApp().i18n;
  const { loop } = step;
  const mode = loopMode(loop);
  const set = (fields: LoopPatch) => patch({ loop: withFields(loop ?? {}, fields) });
  const conditional = mode === "while" || mode === "until";
  const names = [
    ...(mode === "forEach" ? [`{{loop.${loop?.as || DEFAULT_ITEM}}}`, "{{loop.count}}"] : []),
    ...(mode === "times" ? ["{{loop.count}}"] : []),
    "{{loop.index}}",
  ];
  const change = (next: LoopMode | undefined) => {
    if (!next) return patch({ loop: undefined });
    const cleared: LoopPatch = { as: undefined };
    for (const other of LOOP_MODES) cleared[other] = undefined;
    // Sans maximum, une condition jamais remplie tournerait sans fin.
    const bound = next === "while" || next === "until";
    set({
      ...cleared,
      ...START[next],
      ...(bound && { maxIterations: loop?.maxIterations ?? 100 }),
    });
  };
  const expression = (key: "while" | "until" | "breakWhen", label: string, example: string) => (
    <Field label={t(label)}>
      <Input
        className="font-editor"
        spellCheck={false}
        placeholder={example}
        value={loop?.[key] ?? ""}
        // Une condition de boucle vide reste, signalée ; `breakWhen` est facultatif.
        onChange={(e) => set({ [key]: e.target.value || (key === "breakWhen" ? undefined : "") })}
      />
    </Field>
  );

  return (
    <div className="flex max-w-2xl flex-col gap-2 p-3">
      <Field label={t("automation-loop-mode")}>
        <Select
          value={mode ?? ""}
          onChange={(e) => change((e.target.value || undefined) as LoopMode | undefined)}
        >
          <option value="">{t("automation-loop-none")}</option>
          {LOOP_MODES.map((name) => (
            <option key={name} value={name}>
              {t(`automation-loop-${name}`)}
            </option>
          ))}
        </Select>
      </Field>
      {mode === "forEach" && <SourceFields loop={loop!} set={set} />}
      {mode === "times" && (
        <NumberField
          label={t("automation-loop-count")}
          value={loop?.times}
          // Vidé, le champ garde le type de boucle.
          onChange={(times) => set({ times: times ?? 0 })}
        />
      )}
      {mode === "while" && expression("while", "automation-loop-condition", "{{ loop.index < 5 }}")}
      {mode === "until" &&
        expression(
          "until",
          "automation-loop-condition",
          `{{ steps.${step.id}.body.$.state == 'done' }}`,
        )}
      {mode && (
        <>
          <NumberField
            label={t("automation-loop-max")}
            placeholder={conditional ? undefined : t("automation-none")}
            value={loop?.maxIterations}
            onChange={(maxIterations) => set({ maxIterations })}
          />
          <DelayField
            label={t("automation-loop-delay")}
            placeholder={t("automation-none")}
            value={loop?.delayMs}
            onChange={(delayMs) => set({ delayMs })}
          />
          {expression("breakWhen", "automation-loop-break", "{{ steps.list.status == 404 }}")}
          <Field label={t("automation-loop-on-error")}>
            <Select
              value={loop?.onError ?? "stop"}
              onChange={(e) =>
                set({
                  onError: e.target.value === "stop" ? undefined : (e.target.value as LoopError),
                })
              }
            >
              {(["stop", "skip", "retry"] as const).map((name) => (
                <option key={name} value={name}>
                  {t(`automation-loop-on-error-${name}`)}
                </option>
              ))}
            </Select>
          </Field>
          <p className="text-fg-muted">
            {t("automation-loop-variables", { names: names.join(", ") })}
          </p>
        </>
      )}
      {!step.group && (
        <>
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
        </>
      )}
    </div>
  );
}

interface SourceFieldsProps {
  loop: LoopDraft;
  set(fields: LoopPatch): void;
}

function SourceFields({ loop, set }: SourceFieldsProps) {
  const { t } = useApp().i18n;
  const { forEach } = loop;
  const source = sourceOf(forEach);
  return (
    <>
      <Field label={t("automation-loop-source")}>
        <Select value={source} onChange={(e) => set({ forEach: EMPTY[e.target.value as Source] })}>
          {SOURCES.map((name) => (
            <option key={name} value={name}>
              {t(`automation-loop-source-${name}`)}
            </option>
          ))}
        </Select>
      </Field>
      {source === "list" ? (
        <ParsedInput
          label={t("automation-loop-list")}
          placeholder={EXAMPLE.list}
          value={forEach as unknown[]}
          format={formatList}
          parse={parseList}
          // Un JSON incomplet attend d'être fini.
          onChange={(list) => list && set({ forEach: list })}
        />
      ) : (
        <Field label={t(source === "file" ? "automation-loop-file" : "automation-loop-expression")}>
          <Input
            className="font-editor"
            spellCheck={false}
            placeholder={source === "file" ? EXAMPLE.file : "{{ steps.search.ids }}"}
            value={typeof forEach === "string" ? forEach : (forEach as { file: string }).file}
            onChange={(e) =>
              set({ forEach: source === "file" ? { file: e.target.value } : e.target.value })
            }
          />
        </Field>
      )}
      <Field label={t("automation-loop-as")}>
        <Input
          spellCheck={false}
          placeholder={DEFAULT_ITEM}
          value={loop.as ?? ""}
          onChange={(e) => set({ as: e.target.value.trim() || undefined })}
        />
      </Field>
    </>
  );
}
