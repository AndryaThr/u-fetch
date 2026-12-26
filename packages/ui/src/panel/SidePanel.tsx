import { useCallback } from "react";
import type { CollectionInfo, IndexEntry } from "../bindings";
import { AssistantChat, GitSection, NotesSection } from "../advanced";
import { useApp } from "../context";
import { useEssential } from "../essential";
import { Icon, type IconName } from "../icons";
import { SECTIONS, type Section } from "../navigation";
import { useSignal } from "../reactive";
import { isRequestKind } from "../tree/TreePane";
import { Button } from "../ui/button";
import { Empty } from "../ui/empty";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "../ui/tabs";
import { CodeSection } from "./CodeSection";
import { HistorySection } from "./HistorySection";
import { useAnswer } from "./hooks";
import { InfoSection } from "./InfoSection";
import { openNotes } from "./notes";

const ICONS: Record<Section, IconName> = {
  info: "status.info",
  notes: "app.notes",
  code: "action.code",
  git: "git.branch",
  history: "app.history",
  assistant: "protocol.llm",
};

/** Protocoles sans générateur de code. */
const NO_CODE: readonly string[] = ["mqtt", "mcp"];

/**
 * Panneau latéral droit (plan 79) : ce qui entoure l'élément ouvert. Seule la section
 * affichée est montée, donc calculée.
 */
export function SidePanel({
  collection,
  itemId,
  section,
  busy,
  onSection,
  onProject,
  onClose,
}: {
  collection?: CollectionInfo;
  /** Élément montré ; absent : la collection. */
  itemId?: string;
  section: Section;
  /** Un outil est ouvert : git et les notes se relisent quand il se ferme. */
  busy: boolean;
  onSection(section: Section): void;
  /** Quitte l'élément pour la collection. */
  onProject(): void;
  onClose(): void;
}) {
  const { t } = useApp().i18n;
  return (
    <aside aria-label={t("panel-title")} className="uf-zone flex min-w-0 flex-1 flex-col bg-bg">
      {collection && !collection.missing ? (
        <Content
          key={collection.id}
          collection={collection}
          itemId={itemId}
          section={section}
          busy={busy}
          onSection={onSection}
          onProject={onProject}
          onClose={onClose}
        />
      ) : (
        <>
          <Header title={t("panel-title")} onClose={onClose} />
          <Empty illustration="empty-collection" text={t("panel-empty")} />
        </>
      )}
    </aside>
  );
}

function Header({
  title,
  onProject,
  onClose,
}: {
  title: string;
  onProject?: () => void;
  onClose(): void;
}) {
  const { t } = useApp().i18n;
  return (
    <header className="flex items-center gap-1 border-b border-border py-1 pr-1 pl-3">
      <h2 className="min-w-0 flex-1 truncate font-semibold" title={title}>
        {title}
      </h2>
      {onProject && (
        <Button
          variant="ghost"
          size="icon"
          aria-label={t("panel-show-project")}
          title={t("panel-show-project")}
          onClick={onProject}
        >
          <Icon name="app.collections" />
        </Button>
      )}
      <Button
        variant="ghost"
        size="icon"
        aria-label={t("panel-close")}
        title={t("panel-close")}
        onClick={onClose}
      >
        <Icon name="action.close" />
      </Button>
    </header>
  );
}

function Content({
  collection,
  itemId,
  section,
  busy,
  onSection,
  onProject,
  onClose,
}: {
  collection: CollectionInfo;
  itemId?: string;
  section: Section;
  busy: boolean;
  onSection(section: Section): void;
  onProject(): void;
  onClose(): void;
}) {
  const { i18n, trees, transport } = useApp();
  const essential = useEssential();
  const { t } = i18n;
  const { id } = collection;
  const tree = trees.get(id);
  const entry = useSignal(tree.entries).find((one) => one.id === itemId);
  const notes = useSignal(tree.notes);
  const { value: assistant } = useAnswer(
    useCallback(
      () => (essential ? Promise.resolve(undefined) : transport.assistantStatus(id)),
      [transport, essential, id],
    ),
  );
  const available: Record<Section, boolean> = {
    info: true,
    notes: !essential,
    code: hasCode(entry) && (!essential || entry?.kind === "request"),
    git: entry !== undefined && !essential,
    history: !entry || isRequestKind(entry.kind),
    assistant: assistant?.enabled ?? false,
  };
  const shown = available[section] ? section : "info";
  const count = openNotes(notes, entry?.id);
  return (
    <>
      <Header
        title={entry?.name ?? collection.name}
        onProject={itemId ? onProject : undefined}
        onClose={onClose}
      />
      <Tabs value={shown} onValueChange={(name) => onSection(name as Section)}>
        <TabsList aria-label={t("panel-sections")} className="border-b border-border px-1">
          {SECTIONS.filter((name) => available[name]).map((name) => (
            <TabsTrigger key={name} value={name} title={t(`panel-section-${name}`)}>
              <Icon name={ICONS[name]} />
              <span className="sr-only">
                {name === "notes" && count
                  ? t("panel-notes-open", { count })
                  : t(`panel-section-${name}`)}
              </span>
              {name === shown && <span aria-hidden>{t(`panel-section-${name}`)}</span>}
              {name === "notes" && count > 0 && (
                <span
                  aria-hidden
                  className="rounded-full bg-primary px-1.5 text-[0.85em] text-primary-foreground"
                >
                  {count}
                </span>
              )}
            </TabsTrigger>
          ))}
        </TabsList>
        <TabsContent key={itemId ?? ""} value={shown} className="flex flex-col">
          {shown === "info" && <InfoSection collectionId={id} entry={entry} />}
          {shown === "notes" && <NotesSection collectionId={id} entry={entry} busy={busy} />}
          {shown === "code" && entry && <CodeSection collectionId={id} entry={entry} />}
          {shown === "git" && entry && <GitSection collectionId={id} entry={entry} busy={busy} />}
          {shown === "history" && <HistorySection collectionId={id} itemId={entry?.id} />}
          {shown === "assistant" && (
            <div className="flex flex-col gap-3 p-3">
              <AssistantChat collectionId={id} about={entry?.path} />
            </div>
          )}
        </TabsContent>
      </Tabs>
    </>
  );
}

const hasCode = (entry: IndexEntry | undefined) =>
  entry !== undefined && isRequestKind(entry.kind) && !NO_CODE.includes(entry.kind);
