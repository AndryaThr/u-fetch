import type { BodyFormat, CoreError } from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import type { Settings } from "../settings/settings";
import { Button } from "../ui/button";
import { Menu, MenuCheck, MenuChoice, MenuItem, MenuSeparator } from "../ui/menu";
import type { EditorPreferences } from "./editorSettings";

const INDENTS = ["spaces-2", "spaces-4", "tab"] as const;

/** Affichage d'une réponse : clés de `response.*` dans les paramètres. */
export interface ResponseDisplay extends BodyFormat {
  autoFormat: boolean;
  wordWrap: boolean;
  lineNumbers: boolean;
}

/** Valeurs par défaut, d'après les paramètres. */
export function displayOf(settings: Settings): ResponseDisplay {
  const on = (key: string, fallback: boolean) =>
    settings.get<boolean>(`response.${key}`) ?? fallback;
  return {
    autoFormat: on("autoFormat", true),
    indent: settings.get<BodyFormat["indent"]>("response.indent") ?? "spaces-2",
    sortKeys: on("sortKeys", false),
    wordWrap: on("wordWrap", false),
    lineNumbers: on("lineNumbers", true),
  };
}

export const formatOf = ({ indent, sortKeys }: ResponseDisplay): BodyFormat => ({
  indent,
  sortKeys,
});
export const tabSizeOf = ({ indent }: ResponseDisplay) => (indent === "spaces-2" ? 2 : 4);
export const editorDisplayOf = (display: ResponseDisplay): Partial<EditorPreferences> => ({
  tabSize: tabSizeOf(display),
  wordWrap: display.wordWrap,
  lineNumbers: display.lineNumbers,
});

/** Menu « Format » : vaut pour cette réponse, sauf si on le garde par défaut. */
export function FormatMenu({
  display,
  structured,
  large,
  onChange,
  onError,
}: {
  display: ResponseDisplay;
  /** JSON ou XML : la mise en forme a un sens. */
  structured: boolean;
  /** Réponse lue par fenêtres : ses lignes ne se replient pas. */
  large: boolean;
  onChange(display: ResponseDisplay): void;
  onError(error: CoreError): void;
}) {
  const { i18n, settings } = useApp();
  const { t } = i18n;
  const check = (key: "autoFormat" | "sortKeys" | "wordWrap" | "lineNumbers", disabled = false) => (
    <MenuCheck
      checked={display[key]}
      disabled={disabled}
      onCheckedChange={(checked) => onChange({ ...display, [key]: checked === true })}
    >
      {t(`viewer-format-${key}`)}
    </MenuCheck>
  );
  const keep = async () => {
    const saved = displayOf(settings);
    try {
      for (const [key, value] of Object.entries(display))
        if (value !== saved[key as keyof ResponseDisplay])
          await settings.set(`response.${key}`, value);
    } catch (reason) {
      onError(reason as CoreError);
    }
  };
  return (
    <Menu
      trigger={
        <Button
          variant="ghost"
          size="icon"
          aria-label={t("viewer-format")}
          title={t("viewer-format")}
        >
          <Icon name="action.format" />
        </Button>
      }
    >
      {structured && (
        <>
          {check("autoFormat")}
          {check("sortKeys", !display.autoFormat)}
          <MenuChoice
            label={t("viewer-format-indent")}
            value={display.indent}
            options={INDENTS.map((id) => [id, t(`setting-response-indent-option-${id}`)])}
            onChange={(indent) => onChange({ ...display, indent })}
          />
          <MenuSeparator />
        </>
      )}
      {check("wordWrap", large)}
      {check("lineNumbers")}
      <MenuSeparator />
      <MenuItem onSelect={() => void keep()}>{t("viewer-format-keep")}</MenuItem>
    </Menu>
  );
}
