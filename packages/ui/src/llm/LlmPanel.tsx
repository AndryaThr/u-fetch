import { useApp } from "../context";
import { Icon } from "../icons";
import { OptionsForm } from "../realtime/OptionsForm";
import type { FieldSpec, RealtimeDraft } from "../realtime/model";
import { LLM_PROVIDERS, type LlmDraft, type LlmMessageDraft } from "../request/model";
import { Button } from "../ui/button";
import { Input, Select, Textarea } from "../ui/field";

const ROLES = ["user", "assistant", "system", "tool"] as const;

const FIELDS: readonly FieldSpec[] = [
  { path: "params.stream", kind: "boolean", label: "llm-option-stream" },
  { path: "params.temperature", kind: "number", label: "llm-option-temperature" },
  { path: "params.topP", kind: "number", label: "llm-option-topP" },
  { path: "params.maxTokens", kind: "number", label: "llm-option-maxTokens" },
  { path: "tools", kind: "json", label: "llm-option-tools" },
  { path: "pricing.inputPerMTok", kind: "number", label: "llm-option-inputPrice" },
  { path: "pricing.outputPerMTok", kind: "number", label: "llm-option-outputPrice" },
];

const area = "w-full resize-y [field-sizing:content] min-h-16 max-h-96";

/** Modèle, conversation, paramètres et outils d'une requête LLM (plan 50). */
export default function LlmPanel({
  draft,
  onChange,
}: {
  draft: LlmDraft;
  onChange(patch: Partial<LlmDraft>): void;
}) {
  const { t } = useApp().i18n;
  const messages = draft.messages ?? [];
  const setMessages = (next: LlmMessageDraft[]) => onChange({ messages: next });
  const patch = (index: number, change: Partial<LlmMessageDraft>) =>
    setMessages(messages.map((message, i) => (i === index ? { ...message, ...change } : message)));
  const swap = (from: number, to: number) => {
    const next = [...messages];
    [next[from], next[to]] = [next[to]!, next[from]!];
    setMessages(next);
  };

  return (
    <div className="flex flex-col">
      <div className="flex flex-wrap items-center gap-2 border-b border-border p-2">
        <Select
          aria-label={t("llm-provider")}
          value={draft.provider}
          onChange={(e) => onChange({ provider: e.target.value as LlmDraft["provider"] })}
        >
          {LLM_PROVIDERS.map((provider) => (
            <option key={provider} value={provider}>
              {t(`llm-provider-${provider}`)}
            </option>
          ))}
        </Select>
        <Input
          className="min-w-40 flex-1"
          aria-label={t("llm-model")}
          placeholder={t("llm-model")}
          value={draft.model}
          onChange={(e) => onChange({ model: e.target.value })}
        />
      </div>
      <div className="flex flex-col gap-3 p-3">
        <label className="flex flex-col gap-1">
          {t("llm-system")}
          <Textarea
            className={area}
            value={draft.system ?? ""}
            onChange={(e) => onChange({ system: e.target.value || undefined })}
          />
        </label>
        <ol aria-label={t("llm-messages")} className="flex flex-col gap-3">
          {messages.map((message, index) => {
            const number = index + 1;
            return (
              <li key={index} className="flex flex-col gap-1.5 rounded-md border border-border p-2">
                <div className="flex items-center gap-1">
                  <Select
                    aria-label={t("llm-role", { number })}
                    value={message.role}
                    onChange={(e) =>
                      patch(index, { role: e.target.value as LlmMessageDraft["role"] })
                    }
                  >
                    {ROLES.map((role) => (
                      <option key={role} value={role}>
                        {t(`llm-role-${role}`)}
                      </option>
                    ))}
                  </Select>
                  {message.role === "tool" && (
                    <Input
                      className="flex-1"
                      aria-label={t("llm-tool-call-id")}
                      placeholder={t("llm-tool-call-id")}
                      value={message.toolCallId ?? ""}
                      onChange={(e) => patch(index, { toolCallId: e.target.value || undefined })}
                    />
                  )}
                  <span className="flex-1" />
                  {(
                    [
                      ["action.up", "llm-message-up", index > 0, () => swap(index, index - 1)],
                      [
                        "action.down",
                        "llm-message-down",
                        index < messages.length - 1,
                        () => swap(index, index + 1),
                      ],
                      [
                        "action.delete",
                        "llm-message-delete",
                        true,
                        () => setMessages(messages.filter((_, i) => i !== index)),
                      ],
                    ] as const
                  ).map(([icon, label, enabled, action]) => (
                    <Button
                      key={icon}
                      variant="ghost"
                      size="icon"
                      aria-label={t(label, { number })}
                      title={t(label, { number })}
                      disabled={!enabled}
                      onClick={action}
                    >
                      <Icon name={icon} />
                    </Button>
                  ))}
                </div>
                <Textarea
                  className={area}
                  aria-label={t("llm-content", { number })}
                  value={message.content}
                  onChange={(e) => patch(index, { content: e.target.value })}
                />
                {message.toolCalls?.map((call, at) => (
                  <code key={at} className="font-editor break-all text-fg-muted">
                    {`${call.name}(${call.arguments})`}
                  </code>
                ))}
              </li>
            );
          })}
        </ol>
        <Button
          variant="ghost"
          className="self-start"
          onClick={() => setMessages([...messages, { role: "user", content: "" }])}
        >
          <Icon name="action.new" />
          {t("llm-message-add")}
        </Button>
      </div>
      <h2 className="border-t border-border px-3 pt-3 font-semibold">{t("llm-options")}</h2>
      <OptionsForm
        fields={FIELDS}
        draft={draft as unknown as RealtimeDraft}
        edit={(change) =>
          onChange(change(draft as unknown as RealtimeDraft) as unknown as LlmDraft)
        }
      />
      <p className="px-3 pb-3 text-fg-muted">{t("llm-tools-hint")}</p>
    </div>
  );
}
