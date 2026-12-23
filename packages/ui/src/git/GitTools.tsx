import { useState } from "react";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { Textarea } from "../ui/field";
import type { GitPanelProps } from "./GitShared";

/** Outils : .gitignore éditable, Git LFS et sous-modules signalés, driver de merge (plan 37). */
export function GitTools({ collectionId, snapshot, busy, act }: GitPanelProps) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  // Le texte édité n'est retenu que pour la version de .gitignore dont il vient.
  const [edited, setEdited] = useState({ base: snapshot.ignore, text: snapshot.ignore });
  const text = edited.base === snapshot.ignore ? edited.text : snapshot.ignore;

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-auto">
      <section aria-label={t("git-ignore")} className="flex flex-col gap-2">
        <h3 className="font-semibold">{t("git-ignore")}</h3>
        <p className="text-fg-muted">{t("git-ignore-help")}</p>
        <Textarea
          aria-label={t("git-ignore-label")}
          className="font-output"
          rows={10}
          value={text}
          onChange={(event) => setEdited({ base: snapshot.ignore, text: event.target.value })}
        />
        <Button
          className="self-start"
          variant="primary"
          disabled={busy}
          onClick={() => act(() => transport.gitWriteIgnore(collectionId, text))}
        >
          {t("git-ignore-save")}
        </Button>
      </section>

      <section
        aria-label={t("git-extras-title")}
        className="flex flex-col gap-2 border-t border-border pt-2"
      >
        <h3 className="font-semibold">{t("git-extras-title")}</h3>
        {snapshot.extras.lfs && <p className="text-warning">{t("git-lfs-warning")}</p>}
        {snapshot.extras.submodules.length > 0 && (
          <p className="text-warning">
            {t("git-submodules-warning", { list: snapshot.extras.submodules.join(", ") })}
          </p>
        )}
      </section>

      {snapshot.driver === false && (
        <section className="flex flex-col gap-2 border-t border-border pt-2">
          <p className="text-fg-muted">{t("git-driver-help")}</p>
          <Button
            className="self-start"
            disabled={busy}
            onClick={() => act(() => transport.gitDriverInstall(collectionId))}
          >
            {t("git-driver-install")}
          </Button>
        </section>
      )}
    </div>
  );
}
