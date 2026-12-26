import type { IconName } from "@u-fetch/ui/icons";
import type { Lang } from "./text";

/** Page sans fichier markdown : écrite depuis les JSON Schemas. */
export const FORMAT = "docs/format-reference.md";

/** Adresse d'une page ; l'anglais est à la racine. */
export function href(lang: Lang, file: string): string {
  const stem = file.replace(/\.md$/, "").replace(/(^|\/)index$/, "");
  return `/${lang === "en" ? "" : `${lang}/`}${stem ? `${stem}/` : ""}`;
}

export interface Group {
  icon: IconName;
  title: Record<Lang, string>;
  /** Fichiers, ou un dossier dont les pages se suivent dans un sous-groupe replié. */
  pages: string[] | string;
}

/** Sommaire de la documentation ; `cli/` et `ci/` suivent leurs fichiers. */
const GROUPS: Group[] = [
  {
    icon: "app.home",
    title: { en: "Start", fr: "Démarrer", es: "Empezar" },
    pages: ["getting-started", "installation", "requests", "variables", "authentication", "faq"],
  },
  {
    icon: "action.import",
    title: {
      en: "Move from another tool",
      fr: "Venir d’un autre outil",
      es: "Venir de otra herramienta",
    },
    pages: [
      "import-export",
      "migrate/postman",
      "migrate/insomnia",
      "migrate/bruno",
      "migrate/soapui",
    ],
  },
  {
    icon: "app.automation",
    title: { en: "Test and automate", fr: "Tester et automatiser", es: "Probar y automatizar" },
    pages: ["scripts", "automations", "mock", "load"],
  },
  {
    icon: "app.collections",
    title: { en: "Work", fr: "Travailler", es: "Trabajar" },
    pages: ["protocols", "git", "capture", "settings"],
  },
  {
    icon: "app.plugins",
    title: { en: "Plugins", fr: "Plugins", es: "Plugins" },
    pages: ["plugins", "plugin-guide"],
  },
  {
    icon: "protocol.http",
    title: { en: "Web version", fr: "Version web", es: "Versión web" },
    pages: ["web", "browser-limits"],
  },
  {
    icon: "tree.example",
    title: { en: "File format", fr: "Format de fichiers", es: "Formato de archivos" },
    pages: ["format", "format-reference"],
  },
  {
    icon: "action.run",
    title: {
      en: "Continuous integration",
      fr: "Intégration continue",
      es: "Integración continua",
    },
    pages: "ci/",
  },
  {
    icon: "app.command",
    title: { en: "Command line", fr: "Ligne de commande", es: "Línea de comandos" },
    pages: "cli/",
  },
];

export interface Section extends Omit<Group, "pages"> {
  files: string[];
}

/** Groupes avec leurs fichiers ; une page oubliée arrête la construction. */
export function sections(files: readonly string[]): Section[] {
  const docs = files.filter((file) => file.startsWith("docs/"));
  const all = GROUPS.map(({ pages, ...group }) => ({
    ...group,
    files:
      typeof pages === "string"
        ? docs
            .filter((file) => file.startsWith(`docs/${pages}`))
            .sort((a, b) => Number(b.endsWith("/index.md")) - Number(a.endsWith("/index.md")))
        : pages.map((page) => `docs/${page}.md`),
  }));
  const listed = all.flatMap((group) => group.files);
  const lost = [
    ...docs.filter((file) => !listed.includes(file)),
    ...listed.filter((file) => !docs.includes(file)),
  ];
  if (lost.length > 0) throw new Error(`sommaire incomplet : ${lost.join(", ")}`);
  return all;
}
