import { useCallback, useEffect, useState, type ReactNode } from "react";
import type { CoreError, IndexEntry, NoteEdit, NoteView } from "../bindings";
import { useApp } from "../context";
import { fieldLabel } from "../git/Changes";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import type { AnyRequestDraft } from "../request/model";
import { useDraft } from "../request/useRequest";
import { MarkdownField, RichView } from "../richtext/RichText";
import { isRequestKind } from "../tree/TreePane";
import { Button } from "../ui/button";
import { Field, Select } from "../ui/field";
import { Menu, MenuItem } from "../ui/menu";
import { ConfirmDialog, ErrorText } from "../ui/notice";
import { useAnswer, useKept, useRevision } from "./hooks";
import { seenKey, threads, unseen, type Thread } from "./notes";

type Filter = "open" | "resolved";

/** Notes d'équipe d'un élément, ou de tout le projet (plan 79). */
export function NotesSection({
  collectionId,
  entry,
  busy,
}: {
  collectionId: string;
  entry?: IndexEntry;
  busy: boolean;
}) {
  const { i18n, transport, trees } = useApp();
  const { t } = i18n;
  const tree = trees.get(collectionId);
  const heads = useSignal(tree.notes);
  const entries = useSignal(tree.entries);
  const revision = useRevision(collectionId);
  const { value: notes, error } = useAnswer(
    useCallback(
      () => transport.notesList(collectionId),
      // oxlint-disable-next-line react-hooks/exhaustive-deps
      [transport, collectionId, revision, heads, busy],
    ),
  );
  const { value: people } = useAnswer(
    useCallback(() => transport.gitPeople(collectionId), [transport, collectionId]),
  );
  const [failure, setFailure] = useState<CoreError>();
  const [filter, setFilter] = useState<Filter>("open");
  const [whole, setWhole] = useState(false);
  const [composing, setComposing] = useState(false);
  const project = whole || !entry;
  const all = threads(notes ?? []);
  const here = all.filter(({ note }) => project || note.item === entry?.id);
  const shown = here.filter(({ note }) => note.resolved === (filter === "resolved"));
  const fresh = useFresh(collectionId, notes, here);

  const save = async (note: NoteEdit) => {
    setFailure(undefined);
    try {
      return await transport.noteSave(collectionId, note);
    } catch (reason) {
      setFailure(reason as CoreError);
      return undefined;
    }
  };
  const remove = (id: string) =>
    void transport.noteDelete(collectionId, id).then(() => setFailure(undefined), setFailure);
  const shared = { collectionId, people: people ?? [], onSave: save, onRemove: remove, fresh };

  return (
    <div className="flex flex-col gap-3 p-3">
      <ErrorText error={[error, failure]} />
      <div className="flex flex-wrap items-center gap-1">
        {(["open", "resolved"] as const).map((name) => (
          <Button
            key={name}
            variant="ghost"
            aria-pressed={filter === name}
            onClick={() => setFilter(name)}
          >
            {t(`notes-${name}`, {
              count: here.filter(({ note }) => note.resolved === (name === "resolved")).length,
            })}
          </Button>
        ))}
        {entry && (
          <Button
            variant="ghost"
            className="ml-auto"
            aria-pressed={whole}
            onClick={() => setWhole(!whole)}
          >
            {t("notes-project")}
          </Button>
        )}
      </div>
      {composing ? (
        <Composer
          {...shared}
          target={{ item: entry?.id }}
          entry={entry}
          label={t("notes-new")}
          onClose={() => setComposing(false)}
        />
      ) : (
        <Button className="self-start" onClick={() => setComposing(true)}>
          <Icon name="action.new" />
          {t("notes-new")}
        </Button>
      )}
      {notes && shown.length === 0 && <p className="text-fg-muted">{t(`notes-none-${filter}`)}</p>}
      <ul className="flex flex-col gap-3">
        {shown.map((thread) => (
          <ThreadView
            key={thread.note.id}
            {...shared}
            thread={thread}
            // Dans la vue du projet, chaque note dit de quoi elle parle.
            about={
              project && thread.note.item
                ? (entries.find((one) => one.id === thread.note.item) ?? "gone")
                : undefined
            }
          />
        ))}
      </ul>
    </div>
  );
}

/** Notes nouvelles à l'ouverture de la section ; les montrer les marque comme lues. */
function useFresh(
  collectionId: string,
  notes: readonly NoteView[] | undefined,
  here: readonly Thread[],
): ReadonlySet<string> {
  const [seen, setSeen] = useKept<readonly string[]>(seenKey(collectionId));
  const visible = here.flatMap(({ note, replies }) => [note, ...replies]);
  // Ce qui était lu à l'ouverture, et les siennes : pas encore commitées, donc pas nouvelles.
  const [before, setBefore] = useState(seen);
  const own = visible.filter((note) => note.state !== "shared").map((note) => note.id);
  if (before && unseen(visible, before).some((id) => own.includes(id)))
    setBefore([...before, ...own]);
  useEffect(() => {
    if (!notes) return;
    const ids = notes.map((note) => note.id);
    if (!seen) {
      // Premier passage : tout ce qui est déjà là est tenu pour connu.
      setSeen(ids);
      return;
    }
    const added = unseen(visible, seen);
    // Les notes supprimées sortent de la liste.
    if (added.length > 0) setSeen([...seen.filter((id) => ids.includes(id)), ...added]);
  }, [notes, visible, seen, setSeen]);
  return new Set(unseen(visible, before));
}

interface Shared {
  collectionId: string;
  people: readonly string[];
  fresh: ReadonlySet<string>;
  /** Rend l'identifiant de la note, rien si l'écriture a échoué. */
  onSave(note: NoteEdit): Promise<string | undefined>;
  onRemove(id: string): void;
}

function ThreadView({
  thread: { note, replies },
  about,
  ...shared
}: Shared & { thread: Thread; about?: IndexEntry | "gone" }) {
  const { i18n, navigation } = useApp();
  const { t } = i18n;
  const { collectionId, onSave } = shared;
  const [replying, setReplying] = useState(false);
  return (
    <li className="flex flex-col gap-2 rounded-md border border-border p-2.5">
      {about === "gone" && <p className="text-warning">{t("notes-item-gone")}</p>}
      {about && about !== "gone" && (
        <button
          type="button"
          className="cursor-pointer self-start text-left text-accent underline"
          onClick={() =>
            about.kind === "folder"
              ? navigation.inspect(collectionId, about.id)
              : navigation.openItem(collectionId, about.id)
          }
        >
          {about.name}
        </button>
      )}
      <NoteBody {...shared} note={note} />
      {replies.length > 0 && (
        <ul className="flex flex-col gap-2 border-l-2 border-border pl-2.5">
          {replies.map((reply) => (
            <li key={reply.id}>
              <NoteBody {...shared} note={reply} />
            </li>
          ))}
        </ul>
      )}
      {replying ? (
        <Composer
          {...shared}
          target={{ item: note.item, replyTo: note.id }}
          label={t("notes-reply")}
          onClose={() => setReplying(false)}
        />
      ) : (
        <div className="flex gap-1">
          <Button variant="ghost" onClick={() => setReplying(true)}>
            <Icon name="action.reply" />
            {t("notes-reply")}
          </Button>
          <Button
            variant="ghost"
            onClick={() => void onSave({ ...editOf(note), resolved: !note.resolved })}
          >
            <Icon name={note.resolved ? "action.reopen" : "status.done"} />
            {t(note.resolved ? "notes-reopen" : "notes-resolve")}
          </Button>
        </div>
      )}
    </li>
  );
}

const editOf = ({ id, item, field, replyTo, resolved, text }: NoteView): NoteEdit => ({
  id,
  item,
  field,
  replyTo,
  resolved,
  text,
});

function NoteBody({ note, ...shared }: Shared & { note: NoteView }) {
  const { i18n, navigation, language } = useApp();
  const { t } = i18n;
  const { collectionId, fresh, onRemove } = shared;
  const [editing, setEditing] = useState(false);
  const [removing, setRemoving] = useState(false);
  const { item, field } = note;
  if (editing)
    return (
      <Composer
        {...shared}
        target={editOf(note)}
        label={t("notes-edit")}
        onClose={() => setEditing(false)}
      />
    );
  return (
    <article className="flex min-w-0 flex-col gap-1">
      <header className="flex items-center gap-2 text-fg-muted">
        <span className="min-w-0 truncate font-semibold">{note.author ?? t("notes-me")}</span>
        {note.date != null && (
          <time dateTime={new Date(note.date * 1000).toISOString()}>
            {new Date(note.date * 1000).toLocaleDateString(language)}
          </time>
        )}
        {fresh.has(note.id) && (
          <span className="font-semibold text-accent">{t("notes-fresh")}</span>
        )}
        {note.state !== "shared" && (
          <span className="min-w-0 truncate text-warning">{t(`notes-state-${note.state}`)}</span>
        )}
        <Menu
          trigger={
            <button
              type="button"
              aria-label={t("notes-actions")}
              className="ml-auto flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-sm hover:bg-bg-hover hover:text-fg"
            >
              <Icon name="action.more" />
            </button>
          }
        >
          <MenuItem onSelect={() => setEditing(true)}>
            <Icon name="action.edit" />
            {t("notes-edit")}
          </MenuItem>
          <MenuItem className="text-danger" onSelect={() => setRemoving(true)}>
            <Icon name="action.delete" />
            {t("notes-delete")}
          </MenuItem>
        </Menu>
      </header>
      {field &&
        (item ? (
          <button
            type="button"
            className="cursor-pointer self-start rounded-sm border border-border px-1.5 hover:bg-bg-hover"
            onClick={() => navigation.goToField(collectionId, { itemId: item, field })}
          >
            {fieldLabel(i18n, field)}
          </button>
        ) : (
          <span>{fieldLabel(i18n, field)}</span>
        ))}
      <RichView text={note.text} collectionId={collectionId} />
      {removing && (
        <ConfirmDialog
          title={t("notes-delete")}
          confirm={t("notes-delete")}
          onClose={() => setRemoving(false)}
          onConfirm={() => onRemove(note.id)}
        >
          {t(note.replyTo ? "notes-delete-reply-confirm" : "notes-delete-confirm")}
        </ConfirmDialog>
      )}
    </article>
  );
}

interface Written {
  text: string;
  field?: string | null;
}

/** Note, réponse ou modification en cours ; gardée si le panneau se ferme avant l'envoi. */
function Composer({
  collectionId,
  people,
  target,
  entry,
  label,
  onSave,
  onClose,
}: Shared & {
  target: NoteEdit;
  /** Élément dont on peut viser un champ. */
  entry?: IndexEntry;
  label: string;
  onClose(): void;
}) {
  const { t } = useApp().i18n;
  const place = [target.id, target.replyTo, target.item].map((id) => id ?? "").join(":");
  const [kept, keep] = useKept<Written>(`note:${collectionId}:${place}`);
  const { text, field }: Written = kept ?? { text: target.text ?? "", field: target.field };
  const [sending, setSending] = useState(false);
  const empty = !text.trim();
  const send = async () => {
    if (empty || sending) return;
    setSending(true);
    const id = await onSave({ ...target, text, field: field || null });
    setSending(false);
    if (id === undefined) return;
    keep(undefined);
    onClose();
  };
  return (
    <div className="flex flex-col gap-2">
      <MarkdownField
        autoFocus
        value={text}
        label={label}
        collectionId={collectionId}
        people={people}
        onChange={(next) => keep({ text: next, field })}
        onSubmit={() => void send()}
      >
        <Button
          onClick={() => {
            if (empty || text === target.text) keep(undefined);
            onClose();
          }}
        >
          {t("collection-cancel")}
        </Button>
        <Button variant="primary" disabled={empty || sending} onClick={() => void send()}>
          {t(target.id ? "notes-save" : "notes-send")}
        </Button>
      </MarkdownField>
      {entry && isRequestKind(entry.kind) && (
        <RequestField
          collectionId={collectionId}
          itemId={entry.id}
          value={field ?? ""}
          onChange={(next) => keep({ text, field: next })}
        />
      )}
      <p className="flex gap-1.5 text-fg-muted">
        <Icon name="status.info" className="mt-0.5" />
        {t("notes-visible")}
      </p>
    </div>
  );
}

/** Champ de la requête visé par la note : ses en-têtes et paramètres y sont nommés. */
function RequestField({
  collectionId,
  itemId,
  value,
  onChange,
}: {
  collectionId: string;
  itemId: string;
  value: string;
  onChange(field: string): void;
}): ReactNode {
  const { i18n } = useApp();
  const { draft } = useDraft(collectionId, itemId);
  const fields = fieldsOf(draft);
  return (
    <Field label={i18n.t("notes-field")}>
      <Select value={value} onChange={(e) => onChange(e.target.value)}>
        <option value="">{i18n.t("notes-field-none")}</option>
        {[...new Set(value ? [...fields, value] : fields)].map((field) => (
          <option key={field} value={field}>
            {fieldLabel(i18n, field)}
          </option>
        ))}
      </Select>
    </Field>
  );
}

const named = (list: unknown, prefix: string) =>
  (Array.isArray(list) ? (list as { name?: string }[]) : [])
    .filter((row) => row.name)
    .map((row) => `${prefix}[${row.name}]`);

function fieldsOf(draft: AnyRequestDraft | undefined): string[] {
  if (!draft) return [];
  const { headers, params } = draft as { headers?: unknown; params?: unknown };
  return [
    "url",
    ...named(params, "params"),
    "headers",
    ...named(headers, "headers"),
    "body",
    "auth",
    "scripts",
  ];
}
