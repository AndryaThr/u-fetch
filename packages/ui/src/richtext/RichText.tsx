import {
  lazy,
  Suspense,
  useState,
  type ComponentProps,
  type MouseEvent,
  type ReactNode,
} from "react";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Markdown } from "../llm/Markdown";
import { useSignal } from "../reactive";
import { CodeEditor } from "../request/CodeEditor";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { ConfirmDialog } from "../ui/notice";

const RichEditor = lazy(() => import("./RichEditor"));

/** Markdown d'une description ou d'une note, à lire : les citations suivent les renommages. */
export function RichView({ text, collectionId }: { text: string; collectionId: string }) {
  const { i18n, trees, navigation, transport } = useApp();
  const { t } = i18n;
  const entries = useSignal(trees.get(collectionId).entries);
  const [leaving, setLeaving] = useState<string>();
  return (
    <>
      <Markdown
        variables
        text={text}
        onLink={setLeaving}
        item={(id) => {
          const entry = entries.find((one) => one.id === id);
          return entry && { name: entry.name, open: () => navigation.openItem(collectionId, id) };
        }}
      />
      {leaving && (
        <ConfirmDialog
          title={t("richtext-leave-title")}
          confirm={t("richtext-leave-confirm")}
          variant="primary"
          onClose={() => setLeaving(undefined)}
          onConfirm={() => void transport.openExternal(leaving).catch(() => {})}
        >
          <span className="break-all select-text">{leaving}</span>
        </ConfirmDialog>
      )}
    </>
  );
}

/** Texte à lire, puis à modifier au clic ; `onChange` reçoit du markdown. */
export function RichText({
  value,
  label,
  add,
  collectionId,
  className,
  onChange,
}: {
  value: string;
  label: string;
  /** Invitation affichée quand il n'y a rien. */
  add: string;
  collectionId: string;
  className?: string;
  onChange(markdown: string): void;
}) {
  const { t } = useApp().i18n;
  const [editing, setEditing] = useState(false);
  if (!editing) {
    if (!value.trim())
      return (
        <Button variant="ghost" className="self-start" onClick={() => setEditing(true)}>
          <Icon name="action.new" />
          {add}
        </Button>
      );
    const onClick = (e: MouseEvent) => {
      // Un lien ou une sélection de texte n'ouvre pas l'éditeur.
      const target = e.target as Element;
      if (!e.currentTarget.contains(target) || target.closest("button")) return;
      if (!window.getSelection()?.toString()) setEditing(true);
    };
    return (
      <div className={cn("group/text relative flex min-w-0 items-start gap-2", className)}>
        {/* Raccourci à la souris : le bouton voisin fait la même chose au clavier. */}
        <div className="min-w-0 flex-1 cursor-text" onClick={onClick}>
          <RichView text={value} collectionId={collectionId} />
        </div>
        <Button
          variant="ghost"
          size="icon"
          aria-label={t("richtext-edit", { name: label })}
          title={t("richtext-edit", { name: label })}
          onClick={() => setEditing(true)}
        >
          <Icon name="action.edit" />
        </Button>
      </div>
    );
  }
  return (
    <MarkdownField
      autoFocus
      className={className}
      value={value}
      label={label}
      collectionId={collectionId}
      onChange={onChange}
    >
      <Button onClick={() => setEditing(false)}>{t("richtext-done")}</Button>
    </MarkdownField>
  );
}

/** Éditeur riche, qui montre aussi le markdown ; `children` : boutons à sa suite. */
export function MarkdownField({
  className,
  children,
  ...editor
}: ComponentProps<typeof RichEditor> & { children?: ReactNode }) {
  const { t } = useApp().i18n;
  const [source, setSource] = useState(false);
  return (
    <div className={cn("flex min-h-0 flex-col gap-1", className)}>
      {source ? (
        <div className="h-60 rounded-md border border-border">
          <CodeEditor label={editor.label} value={editor.value} onChange={editor.onChange} />
        </div>
      ) : (
        <Suspense fallback={<p role="status">{t("request-loading")}</p>}>
          <RichEditor className="max-h-[60vh] min-h-40" {...editor} />
        </Suspense>
      )}
      <div className="flex flex-wrap justify-end gap-1">
        <Button variant="ghost" aria-pressed={source} onClick={() => setSource(!source)}>
          {t("richtext-source")}
        </Button>
        {children}
      </div>
    </div>
  );
}
