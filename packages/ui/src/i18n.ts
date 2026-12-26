import { FluentBundle, FluentResource, type FluentVariable } from "@fluent/bundle";
import { negotiateLanguages } from "@fluent/langneg";
import { createSignal, type Accessor } from "./reactive";
import type { CoreError } from "./bindings";

export const LANGUAGES = ["en", "fr", "es"] as const;
export type Language = (typeof LANGUAGES)[number];

// Sources uniques : locales/<langue>/*.ftl, partagées avec le cœur Rust (plan 06).
// `cli.ftl` et `report.ftl` ne servent qu'au cœur et au CLI, `admin.ftl` qu'à
// l'administration du site, qui le donne à `createI18n`.
const shared = import.meta.glob<string>(
  ["../../../locales/*/*.ftl", "!**/{admin,cli,report}.ftl"],
  { query: "?raw", import: "default", eager: true },
);

function createBundle(language: Language, sources: Record<string, string>): FluentBundle {
  // Langues livrées toutes LTR : pas de marques d’isolation bidi autour des arguments.
  const bundle = new FluentBundle(language, { useIsolating: false });
  for (const [path, source] of Object.entries(sources)) {
    if (path.includes(`/locales/${language}/`)) {
      const errors = bundle.addResource(new FluentResource(source));
      if (errors.length > 0) throw errors[0];
    }
  }
  return bundle;
}

const bundlesOf = (sources: Record<string, string>) =>
  new Map<Language, FluentBundle>(LANGUAGES.map((l) => [l, createBundle(l, sources)]));
const common = bundlesOf(shared);

/** Première langue livrée parmi celles demandées, sinon `en`. */
export function negotiate(requested: readonly string[]): Language {
  const [best] = negotiateLanguages(requested, LANGUAGES, {
    strategy: "lookup",
    defaultLocale: "en",
  });
  return (LANGUAGES as readonly string[]).includes(best ?? "") ? (best as Language) : "en";
}

export type Args = Record<string, FluentVariable>;

export interface I18n {
  language: Accessor<Language>;
  /** Change la langue à chaud : chaque texte affiché via `t` se met à jour. */
  setLanguage(language: Language): void;
  /** Texte du message `id`, avec repli sur l'anglais. */
  t(id: string, args?: Args): string;
  /** Texte d'une erreur du cœur (`error-<code>`), produit au dernier moment. */
  error(error: CoreError): string;
}

/** `extra` : textes en plus de ceux de l'application, par chemin comme `import.meta.glob`. */
export function createI18n(initial: Language, extra?: Record<string, string>): I18n {
  const bundles = extra ? bundlesOf({ ...shared, ...extra }) : common;
  const [language, setLanguage] = createSignal<Language>(initial);

  const format = (id: string, args?: Args): string | undefined => {
    for (const lang of [language(), "en" as const]) {
      const bundle = bundles.get(lang)!;
      const message = bundle.getMessage(id);
      // Avec une liste d'erreurs, une variable absente s'affiche `{$nom}` ; sans,
      // Fluent lève et l'écran entier disparaîtrait.
      if (message?.value) return bundle.formatPattern(message.value, args, []);
    }
    return undefined;
  };

  return {
    language,
    setLanguage,
    t: (id, args) => format(id, args) ?? id,
    error: (error) => {
      const args: Args = { code: error.code };
      for (const [name, value] of Object.entries(error.args)) {
        if (value !== null) args[name] = value;
      }
      return format(`error-${error.code}`, args) ?? format("error-unknown", args) ?? error.code;
    },
  };
}
