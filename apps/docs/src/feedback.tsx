import { Icon } from "@u-fetch/ui/icons";
import { createI18n } from "@u-fetch/ui/i18n";
import { Input, Textarea } from "@u-fetch/ui/ui/field";
import type { ComponentProps, ReactNode } from "react";
import { LINK, PRIMARY } from "./layout";
import { href } from "./pages";
import { CONTACT, TEXT, type Lang } from "./text";

const KINDS = ["bug", "improvement", "remark", "other"] as const;
/** Affiché seulement quand « Bug » est coché. */
const BUG_ONLY = "hidden group-has-[[value=bug]:checked]:flex";

/**
 * Formulaire de feedback du site : mêmes mots que l'application (`locales/`), envoyé par
 * `send.ts`. Sans script, la page donne l'adresse de contact.
 */
export function Feedback({ lang }: { lang: Lang }) {
  const { t } = createI18n(lang);
  const text = TEXT[lang].feedback;
  const field = (
    name: string,
    max: number,
    { rows, hint, className = "", ...props }: FieldProps = {},
  ) => {
    const common = {
      id: `feedback-${name}`,
      name,
      maxLength: max,
      "aria-describedby": hint && `feedback-${name}-hint`,
    };
    return (
      <div className={`flex flex-col gap-1.5 ${className}`}>
        <label htmlFor={common.id} className="font-semibold">
          {t(`feedback-field-${name}`)}
        </label>
        {rows ? (
          <Textarea {...common} rows={rows} spellCheck required={props.required} />
        ) : (
          <Input {...common} {...props} />
        )}
        {hint && (
          <p id={`feedback-${name}-hint`} className="text-[0.9em] text-fg-muted">
            {hint}
          </p>
        )}
      </div>
    );
  };
  return (
    <main id="content" className="mx-auto w-full max-w-[760px] px-4 py-14 sm:px-6">
      <h1 className="text-[clamp(1.9rem,1.4rem+1.6vw,2.6rem)] leading-tight font-semibold tracking-tight">
        {t("feedback-title")}
      </h1>
      <p className="mt-3 text-[1.1rem] text-fg-muted">{t("feedback-text")}</p>
      <noscript>
        <p className="mt-6">
          {text.mail}{" "}
          <a className={LINK} href={`mailto:${CONTACT}`}>
            {CONTACT}
          </a>
        </p>
      </noscript>
      <form id="feedback" className="js group mt-8 flex flex-col gap-5" noValidate={false}>
        <fieldset>
          <legend className="mb-1.5 font-semibold">{t("feedback-kind")}</legend>
          <div className="flex flex-wrap gap-2">
            {KINDS.map((kind) => (
              <label
                key={kind}
                className="relative flex min-h-control cursor-pointer items-center rounded-md border border-input bg-control px-3 hover:bg-bg-hover has-checked:border-accent has-checked:bg-bg-selected has-checked:ring-1 has-checked:ring-accent has-focus-visible:outline-2 has-focus-visible:outline-focus"
              >
                <input
                  type="radio"
                  name="kind"
                  value={kind}
                  defaultChecked={kind === "bug"}
                  className="sr-only"
                />
                {t(`feedback-kind-${kind}`)}
              </label>
            ))}
          </div>
        </fieldset>
        {field("title", 120, { required: true })}
        {field("message", 5000, { rows: 6, required: true, hint: t("feedback-message-hint") })}
        {field("steps", 2000, { rows: 3, className: BUG_ONLY })}
        {field("expected", 2000, { rows: 2, className: BUG_ONLY })}
        {field("actual", 2000, { rows: 2, className: BUG_ONLY })}
        {field("email", 254, {
          type: "email",
          autoComplete: "email",
          hint: t("feedback-email-hint"),
        })}
        {/* Piège à robots : hors de l'écran, du clavier et des lecteurs d'écran. */}
        <div aria-hidden="true" className="absolute -left-[9999px]">
          <input name="website" tabIndex={-1} autoComplete="off" />
        </div>
        <fieldset className="rounded-md border border-border p-4">
          <label className="flex cursor-pointer items-center gap-2">
            <input type="checkbox" name="technical" defaultChecked />
            {t("feedback-technical")}
          </label>
          <dl className="mt-2 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
            {(["system", "language"] as const).map((name) => (
              <div key={name} className="contents">
                <dt className="text-fg-muted">{t(`feedback-technical-${name}`)}</dt>
                <dd data-technical={name} className="font-editor" />
              </div>
            ))}
          </dl>
        </fieldset>
        <div
          id="feedback-secret"
          role="alert"
          hidden
          className="flex gap-3 rounded-md border border-warning p-4"
        >
          <Icon name="status.warning" className="mt-1 text-warning" />
          <div className="flex flex-col items-start gap-2">
            <p>
              <strong>{t("feedback-secret-title")}</strong> <span data-fields />
            </p>
            <p>{t("feedback-secret-text")}</p>
            <button
              type="button"
              className="inline-flex h-control cursor-pointer items-center rounded-md border border-danger px-3 text-danger hover:bg-bg-hover"
            >
              {t("feedback-send-anyway")}
            </button>
          </div>
        </div>
        <Message id="feedback-error" role="alert" className="text-danger" />
        {["wait", "unreachable", "already-received", "email", "refused"].map((code) => (
          <template key={code} data-error={code}>
            {i18nTemplate(t, code)}
          </template>
        ))}
        <div className="flex flex-wrap items-center justify-between gap-3">
          <a href={href(lang, "legal/privacy.md")} className={LINK}>
            {t("feedback-privacy")}
          </a>
          <button
            type="submit"
            className={`${PRIMARY} h-11 cursor-pointer px-5 disabled:cursor-default disabled:opacity-60`}
          >
            <Icon name="action.send" />
            {t("feedback-send")}
          </button>
        </div>
      </form>
      <section id="feedback-sent" hidden className="mt-8" tabIndex={-1} role="status">
        <h2 className="text-[1.4rem] font-semibold">{t("feedback-sent-title")}</h2>
        <p className="mt-2">{t("feedback-sent-text")}</p>
        <p data-ticket className="my-2 font-editor text-[1.4rem] select-all" />
        <p className="text-fg-muted">{t("feedback-sent-delete")}</p>
      </section>
    </main>
  );
}

interface FieldProps extends Omit<ComponentProps<"input">, "name" | "id"> {
  rows?: number;
  hint?: string;
}

const Message = (props: ComponentProps<"p"> & { children?: ReactNode }) => <p hidden {...props} />;

/** Message d'erreur dont le script remplace `{…}` : Fluent ne part pas au navigateur. */
const i18nTemplate = (t: (id: string, args: Record<string, string>) => string, code: string) =>
  t(`error-feedback-${code}`, { minutes: "{minutes}", reason: "{reason}" });
