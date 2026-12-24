import type { LlmReply } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Button } from "../ui/button";
import { Markdown } from "./Markdown";

/** Réponse d'un modèle : texte au fil de l'eau, puis outils demandés, tokens et coût. */
export default function LlmReplyView({
  text,
  reply,
  onContinue,
}: {
  text: string;
  /** Absent tant que la réponse arrive. */
  reply?: LlmReply;
  /** Ajoute la réponse à la conversation. */
  onContinue?(reply: LlmReply): void;
}) {
  const { i18n, language } = useApp();
  const { t } = i18n;
  const cost = reply?.cost;
  const facts = reply && [
    reply.model,
    t("llm-tokens", { input: reply.inputTokens, output: reply.outputTokens }),
    reply.estimated && t("llm-tokens-estimated"),
    typeof cost === "number" &&
      t("llm-cost", {
        cost: cost.toLocaleString(language, { maximumSignificantDigits: 3, useGrouping: false }),
      }),
    reply.stop && t("llm-stop", { reason: reply.stop }),
  ];
  return (
    <div className="flex flex-col gap-3 p-3">
      {facts && (
        <p aria-label={t("llm-facts")} role="group" className="text-fg-muted">
          {facts.filter(Boolean).join(" · ")}
        </p>
      )}
      {reply?.error && (
        <p role="alert" className="text-danger">
          {reply.error}
        </p>
      )}
      {reply?.reasoning && (
        <details>
          <summary className="cursor-pointer text-fg-muted">{t("llm-reasoning")}</summary>
          <p className="pt-2 whitespace-pre-wrap text-fg-muted select-text">{reply.reasoning}</p>
        </details>
      )}
      {text && <Markdown text={text} />}
      {!!reply?.calls.length && (
        <section aria-label={t("llm-calls")} className="flex flex-col gap-2">
          <h2 className="font-semibold">{t("llm-calls")}</h2>
          <p className="text-fg-muted">{t("llm-calls-hint")}</p>
          {reply.calls.map((call, index) => (
            <div key={index} className="rounded-md border border-border p-2 select-text">
              <strong>{call.name}</strong>
              <pre className="font-editor break-all whitespace-pre-wrap">{call.arguments}</pre>
            </div>
          ))}
        </section>
      )}
      {reply && !reply.error && onContinue && (
        <Button variant="ghost" className="self-start" onClick={() => onContinue(reply)}>
          <Icon name="action.new" />
          {t("llm-continue")}
        </Button>
      )}
    </div>
  );
}
