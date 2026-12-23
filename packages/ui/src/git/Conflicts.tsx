import { useState } from "react";
import type { Choice, ConflictField, ConflictFile, Resolution } from "../bindings";
import { useApp } from "../context";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Textarea } from "../ui/field";
import { placeName } from "./Changes";

const USES = ["mine", "theirs", "edit"] as const;

/** Fichiers en conflit : une version par champ, ou le fichier entier (plan 36). */
export function Conflicts({
  files,
  busy,
  onResolve,
}: {
  files: readonly ConflictFile[];
  busy: boolean;
  onResolve(path: string, resolution: Resolution): void;
}) {
  return files.map((file) => (
    <fieldset key={file.path} className="flex flex-col gap-3 border-t border-border py-3">
      <legend className="pr-2 font-semibold break-all">{file.path}</legend>
      {file.fields ? (
        <Fields
          fields={file.fields}
          busy={busy}
          onResolve={(choices) => onResolve(file.path, { kind: "fields", choices })}
        />
      ) : (
        <WholeFile
          file={file}
          busy={busy}
          onResolve={(resolution) => onResolve(file.path, resolution)}
        />
      )}
    </fieldset>
  ));
}

function Fields({
  fields,
  busy,
  onResolve,
}: {
  fields: readonly ConflictField[];
  busy: boolean;
  onResolve(choices: Record<string, Choice>): void;
}) {
  const { t } = useApp().i18n;
  const [choices, setChoices] = useState<Record<string, Choice>>({});
  return (
    <>
      {fields.map((field) => (
        <FieldConflict
          key={field.path}
          field={field}
          choice={choices[field.path]}
          onChange={(choice) => setChoices((all) => ({ ...all, [field.path]: choice }))}
        />
      ))}
      <Button
        className="self-start"
        disabled={busy || fields.some((field) => !choices[field.path])}
        onClick={() => onResolve(choices)}
      >
        {/* Plus aucun champ en conflit : le fichier a été abîmé, pas les versions. */}
        {t(fields.length > 0 ? "git-conflict-resolve" : "git-conflict-automatic")}
      </Button>
    </>
  );
}

function FieldConflict({
  field,
  choice,
  onChange,
}: {
  field: ConflictField;
  choice?: Choice;
  onChange(choice: Choice): void;
}) {
  const { i18n } = useApp();
  const { t } = i18n;
  const title = placeName(i18n, field);
  const version = (label: string, value?: string | null) => (
    <div className="flex min-w-0 flex-col gap-1">
      <span className="text-fg-muted">{t(label)}</span>
      {value == null ? (
        <em className="text-fg-muted">{t("git-conflict-absent")}</em>
      ) : (
        <pre className="max-h-40 overflow-auto break-all whitespace-pre-wrap" tabIndex={0}>
          {value}
        </pre>
      )}
    </div>
  );
  return (
    <div role="group" aria-label={title} className="flex flex-col gap-2">
      <p>{title}</p>
      <div className="grid grid-cols-3 gap-3">
        {version("git-conflict-mine", field.mine)}
        {version("git-conflict-base", field.base)}
        {version("git-conflict-theirs", field.theirs)}
      </div>
      <div className="flex gap-2">
        {USES.map((use) => (
          <Button
            key={use}
            variant="ghost"
            className={cn(choice?.use === use && "font-semibold")}
            aria-pressed={choice?.use === use}
            onClick={() => onChange(use === "edit" ? { use, text: field.draft } : { use })}
          >
            {t(`git-conflict-${use}`)}
          </Button>
        ))}
      </div>
      {choice?.use === "edit" && (
        <Textarea
          aria-label={t("git-conflict-value")}
          rows={Math.min(12, choice.text.split("\n").length + 1)}
          value={choice.text}
          onChange={(e) => onChange({ use: "edit", text: e.target.value })}
        />
      )}
    </div>
  );
}

/** Supprimé d'un côté, binaire ou illisible : un côté entier, ou le texte à la main. */
function WholeFile({
  file,
  busy,
  onResolve,
}: {
  file: ConflictFile;
  busy: boolean;
  onResolve(resolution: Resolution): void;
}) {
  const { t } = useApp().i18n;
  const [text, setText] = useState<string>();
  return (
    <>
      <p className="text-fg-muted">
        {t(file.deletedBy ? `git-conflict-deleted-${file.deletedBy}` : "git-conflict-whole")}
      </p>
      <div className="flex flex-wrap gap-2">
        <Button disabled={busy} onClick={() => onResolve({ kind: "file", side: "mine" })}>
          {t("git-conflict-keep-mine")}
        </Button>
        <Button disabled={busy} onClick={() => onResolve({ kind: "file", side: "theirs" })}>
          {t("git-conflict-keep-theirs")}
        </Button>
        {file.text != null && text === undefined && (
          <Button variant="ghost" onClick={() => setText(file.text ?? "")}>
            {t("git-conflict-raw")}
          </Button>
        )}
      </div>
      {text !== undefined && (
        <>
          <Textarea
            aria-label={t("git-conflict-text")}
            className="font-output"
            rows={16}
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
          <Button
            className="self-start"
            disabled={busy}
            onClick={() => onResolve({ kind: "text", text })}
          >
            {t("git-conflict-resolve")}
          </Button>
        </>
      )}
    </>
  );
}
