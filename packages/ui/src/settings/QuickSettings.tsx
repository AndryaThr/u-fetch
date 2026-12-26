import { useEffect, useState } from "react";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { Dialog, DialogActions } from "../ui/dialog";
import { ErrorText } from "../ui/notice";
import { SettingRow } from "./SettingRow";
import { fields, type Field } from "./settings";

/** Les seuls paramètres de la version web réduite, dans l'ordre affiché. */
const SHOWN = [
  "general.theme",
  "general.language",
  "general.colorScheme",
  "general.accentColor",
  "general.density",
  "fonts.ui.size",
];

/** Petit panneau de paramètres (plan 83), avec les mêmes champs que l'écran complet. */
export function QuickSettings({ onClose }: { onClose(): void }) {
  const { i18n, transport, settings } = useApp();
  const { t } = i18n;
  const error = useSignal(settings.error);
  useSignal(settings.effective);
  const [all, setAll] = useState<Field[]>([]);
  useEffect(() => {
    void transport.settingsSchema().then((schema) => setAll(fields(schema)));
  }, [transport]);
  return (
    <Dialog title={t("settings-title")} onClose={onClose}>
      <ErrorText error={error} />
      <div className="min-h-0 divide-y divide-border overflow-auto">
        {SHOWN.flatMap((path) => all.filter((field) => field.path === path)).map((field) => (
          <SettingRow key={field.path} field={field} />
        ))}
      </div>
      <DialogActions>
        <Button onClick={onClose}>{t("diagnostics-close")}</Button>
      </DialogActions>
    </Dialog>
  );
}
