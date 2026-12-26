import type { Editor, Range } from "@tiptap/core";
import { Slice } from "@tiptap/pm/model";
import { EditorContent, useEditor, useEditorState } from "@tiptap/react";
import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useApp } from "../context";
import { Icon, type IconName } from "../icons";
import { useSignal } from "../reactive";
import { iconOf } from "../tree/TreePane";
import { Button } from "../ui/button";
import { cn } from "../ui/cn";
import { Input } from "../ui/field";
import { Colors } from "./decorations";
import { openMarkdown, readMarkdown, type MarkdownDocument } from "./markdown";
import { extensions, isSafeLink } from "./schema";
import { suggestions, type Choice, type Choices, type Popup, type PopupHost } from "./suggest";

const MAX_CHOICES = 8;

/** Mises en forme de blocs : barre d'outils et menu `/`. */
const BLOCKS = [
  ["heading1", "text.heading1", (e) => e.toggleHeading({ level: 1 })],
  ["heading2", "text.heading2", (e) => e.toggleHeading({ level: 2 })],
  ["heading3", "text.heading3", (e) => e.toggleHeading({ level: 3 })],
  ["bullets", "text.bullets", (e) => e.toggleBulletList()],
  ["numbers", "text.numbers", (e) => e.toggleOrderedList()],
  ["tasks", "text.tasks", (e) => e.toggleTaskList()],
  ["quote", "text.quote", (e) => e.toggleBlockquote()],
  ["code-block", "text.code-block", (e) => e.toggleCodeBlock()],
  ["table", "text.table", (e) => e.insertTable({ rows: 3, cols: 3, withHeaderRow: true })],
  ["rule", "text.rule", (e) => e.setHorizontalRule()],
] as const satisfies readonly BlockCommand[];
/** Proposées en plus dans une cellule. */
const TABLE = [
  ["table-row", "action.new", (e) => e.addRowAfter()],
  ["table-column", "action.new", (e) => e.addColumnAfter()],
  ["table-row-delete", "action.delete", (e) => e.deleteRow()],
  ["table-column-delete", "action.delete", (e) => e.deleteColumn()],
  ["table-delete", "action.delete", (e) => e.deleteTable()],
] as const satisfies readonly BlockCommand[];
type Chain = ReturnType<Editor["chain"]>;
type BlockCommand = readonly [name: string, icon: IconName, run: (chain: Chain) => Chain];

const ACTIVE: Record<string, [string, Record<string, unknown>?]> = {
  bold: ["bold"],
  italic: ["italic"],
  strike: ["strike"],
  code: ["code"],
  heading2: ["heading", { level: 2 }],
  bullets: ["bulletList"],
  numbers: ["orderedList"],
  tasks: ["taskList"],
  quote: ["blockquote"],
  "code-block": ["codeBlock"],
  link: ["link"],
};
const TOOLBAR = [
  ["bold", "text.bold", (e) => e.toggleBold()],
  ["italic", "text.italic", (e) => e.toggleItalic()],
  ["strike", "text.strike", (e) => e.toggleStrike()],
  ["code", "text.code", (e) => e.toggleCode()],
  ...BLOCKS.filter(([name]) =>
    ["heading2", "bullets", "numbers", "tasks", "quote", "code-block"].includes(name),
  ),
] satisfies readonly BlockCommand[];

/**
 * Texte mis en forme, écrit en markdown (plan 79). `value` fait foi ; `onChange` rend le
 * markdown, où chaque bloc non modifié garde ses octets. Chargé à la première édition.
 */
export default function RichEditor({
  value,
  label,
  collectionId,
  people = [],
  autoFocus = false,
  className,
  onChange,
  onSubmit,
}: {
  value: string;
  label: string;
  /** Collection dont on cite les éléments (`#`) et les variables (`{{`). */
  collectionId: string;
  /** Personnes proposées après `@`. */
  people?: readonly string[];
  autoFocus?: boolean;
  className?: string;
  onChange(markdown: string): void;
  /** Ctrl+Entrée. */
  onSubmit?(): void;
}) {
  const { i18n, trees, environments } = useApp();
  const { t } = i18n;
  const listId = useId();
  const entries = useSignal(trees.get(collectionId).entries);
  const known = useSignal(environments.get(collectionId).state);
  const [popup, setPopup] = useState<Popup>();
  const [selected, setSelected] = useState(0);
  const file = useRef<MarkdownDocument>(undefined);
  /** Dernier texte rendu : le recevoir de nouveau ne recharge rien. */
  const last = useRef<string>(undefined);

  const choices: Choices = (trigger, query, editor) => {
    const wanted = query.trim().toLowerCase();
    const matching = <T,>(list: readonly T[], text: (item: T) => string) =>
      list.filter((item) => text(item).toLowerCase().includes(wanted)).slice(0, MAX_CHOICES);
    const insert = (text: string) => (editor: Editor, range: Range) =>
      void editor.chain().focus().insertContentAt(range, { type: "text", text }).run();
    switch (trigger) {
      case "@":
        return matching(people, (name) => name).map((name) => ({
          id: name,
          label: name,
          run: insert(`@${name} `),
        }));
      case "#":
        return matching(
          entries.filter((entry) => entry.kind !== "example"),
          (entry) => entry.name,
        ).map((entry) => ({
          id: entry.path,
          label: entry.name,
          icon: iconOf(entry.kind, false),
          run: (editor, range) =>
            void editor
              .chain()
              .focus()
              .insertContentAt(range, [
                {
                  type: "text",
                  text: entry.name,
                  marks: [{ type: "link", attrs: { href: `#item:${entry.id}` } }],
                },
                { type: "text", text: " " },
              ])
              .run(),
        }));
      case "{{": {
        const active = known?.environments.find((env) => env.active)?.variables ?? [];
        const names = [...active, ...(known?.collection ?? []), ...(known?.globals ?? [])];
        return matching([...new Set(names.map((v) => v.name))].sort(), (name) => name).map(
          (name) => ({ id: name, label: name, run: insert(`{{${name}}}`) }),
        );
      }
      case "/": {
        const list: readonly BlockCommand[] = [
          ...(editor.isActive("table") ? TABLE : []),
          ...BLOCKS,
        ];
        return matching(list, ([name]) => t(`richtext-${name}`)).map(([name, icon, run]) => ({
          id: name,
          label: t(`richtext-${name}`),
          icon,
          run: (editor, range) => void run(editor.chain().focus().deleteRange(range)).run(),
        }));
      }
    }
  };
  // Les greffons de l'éditeur sont créés une fois ; ils lisent le dernier rendu.
  const latest = useRef({ choices, popup, selected, onChange, onSubmit });
  useEffect(() => {
    latest.current = { choices, popup, selected, onChange, onSubmit };
  });
  const [host] = useState<PopupHost>(() => ({
    choices: (...args) => latest.current.choices(...args),
    show: (next) => {
      setPopup(next);
      setSelected(0);
    },
    onKey: (event) => {
      const { popup, selected } = latest.current;
      if (!popup) return false;
      const count = popup.items.length;
      if (event.key === "ArrowDown") setSelected((selected + 1) % count);
      else if (event.key === "ArrowUp") setSelected((selected - 1 + count) % count);
      else if (event.key === "Enter" || event.key === "Tab") popup.pick(popup.items[selected]!);
      else if (event.key === "Escape") {
        // Ferme la liste, pas le panneau ni le dialogue.
        event.stopPropagation();
        setPopup(undefined);
      } else return false;
      return true;
    },
  }));

  const load = (editor: Editor, markdown: string) => {
    last.current = markdown;
    file.current = openMarkdown(editor.schema, markdown);
    const { doc, tr } = editor.state;
    editor.view.dispatch(
      tr
        .replaceWith(0, doc.content.size, file.current.doc.content)
        .setMeta("addToHistory", false)
        .setMeta("preventUpdate", true),
    );
  };
  const all = useMemo(() => [...extensions, Colors, suggestions(host)], [host]);
  const editor = useEditor(
    {
      extensions: all,
      onCreate: ({ editor }) => {
        load(editor, value);
        if (autoFocus) editor.commands.focus("end");
      },
      onUpdate: ({ editor }) => {
        const markdown = file.current?.write(editor.state.doc);
        if (markdown === undefined || markdown === last.current) return;
        last.current = markdown;
        latest.current.onChange(markdown);
      },
      editorProps: {
        attributes: {
          role: "textbox",
          "aria-multiline": "true",
          "aria-label": label,
          class: "uf-prose min-h-24 flex-1 p-3 outline-none",
        },
        // Un markdown collé est mis en forme ; du HTML collé passe par le schéma, qui ne
        // connaît ni script, ni style, ni image.
        clipboardTextParser: (text, _context, _plain, view) =>
          Slice.maxOpen(readMarkdown(view.state.schema, text)),
        handleKeyDown: (_view, event) => {
          const submit = latest.current.onSubmit;
          if (event.key !== "Enter" || !event.ctrlKey || !submit) return false;
          event.stopPropagation();
          submit();
          return true;
        },
      },
    },
    [all],
  );
  // Fichier relu ailleurs : le texte affiché suit.
  useEffect(() => {
    if (editor && last.current !== undefined && value !== last.current) load(editor, value);
  }, [editor, value]);

  // Le lecteur d'écran suit la liste ouverte pendant la frappe.
  useEffect(() => {
    const element = editor?.isInitialized ? editor.view.dom : undefined;
    if (!element) return;
    if (popup) element.setAttribute("aria-activedescendant", `${listId}-${selected}`);
    else element.removeAttribute("aria-activedescendant");
  }, [editor, popup, selected, listId]);

  return (
    <div
      className={cn(
        "flex min-h-0 flex-col rounded-md border border-border bg-bg focus-within:border-focus",
        className,
      )}
    >
      <Toolbar editor={editor} />
      <EditorContent editor={editor} className="flex min-h-0 flex-1 flex-col overflow-auto" />
      {popup && (
        <PopupList id={listId} popup={popup} selected={selected} label={t("richtext-choices")} />
      )}
    </div>
  );
}

function Toolbar({ editor }: { editor: Editor }) {
  const { t } = useApp().i18n;
  const [linking, setLinking] = useState<string>();
  const [focused, setFocused] = useState(0);
  const active = useEditorState({
    editor,
    selector: ({ editor }) =>
      Object.fromEntries(
        Object.entries(ACTIVE).map(([name, [type, attrs]]) => [name, editor.isActive(type, attrs)]),
      ),
  });
  const move = (e: KeyboardEvent<HTMLDivElement>) => {
    const buttons = [...e.currentTarget.querySelectorAll("button")];
    const at = buttons.indexOf(e.target as HTMLButtonElement);
    const step = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    if (!step || at < 0) return;
    e.preventDefault();
    buttons[(at + step + buttons.length) % buttons.length]?.focus();
  };
  const button = (name: string, icon: IconName, index: number, run: () => void) => (
    <Button
      key={name}
      variant="ghost"
      size="icon"
      tabIndex={index === focused ? 0 : -1}
      aria-label={t(`richtext-${name}`)}
      title={t(`richtext-${name}`)}
      aria-pressed={active[name] ?? false}
      // Le clic garde la sélection du texte.
      onMouseDown={(e) => e.preventDefault()}
      onFocus={() => setFocused(index)}
      onClick={run}
    >
      <Icon name={icon} />
    </Button>
  );
  const applyLink = () => {
    const typed = (linking ?? "").trim();
    const href = !typed || /^[a-z]+:|^#item:/i.test(typed) ? typed : `https://${typed}`;
    if (href && !isSafeLink(href)) return;
    const chain = editor.chain().focus().extendMarkRange("link");
    if (!href) chain.unsetLink().run();
    else if (editor.state.selection.empty && !editor.isActive("link"))
      chain
        .insertContent({ type: "text", text: typed, marks: [{ type: "link", attrs: { href } }] })
        .run();
    else chain.setLink({ href }).run();
    setLinking(undefined);
  };
  return (
    <>
      <div
        role="toolbar"
        aria-label={t("richtext-toolbar")}
        className="flex flex-wrap gap-0.5 border-b border-border p-1"
        onKeyDown={move}
      >
        {TOOLBAR.map(([name, icon, run], index) =>
          button(name, icon, index, () => void run(editor.chain().focus()).run()),
        )}
        {button("link", "text.link", TOOLBAR.length, () =>
          setLinking(String(editor.getAttributes("link").href ?? "")),
        )}
      </div>
      {linking !== undefined && (
        <div className="flex gap-1 border-b border-border p-1">
          <Input
            autoFocus
            className="flex-1"
            aria-label={t("richtext-link-url")}
            placeholder="https://"
            value={linking}
            onChange={(e) => setLinking(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") applyLink();
              else if (e.key === "Escape") {
                setLinking(undefined);
                editor.commands.focus();
              } else return;
              e.preventDefault();
              e.stopPropagation();
            }}
          />
          <Button onClick={applyLink}>{t("richtext-link-apply")}</Button>
        </div>
      )}
    </>
  );
}

/** Liste sous le texte tapé ; le focus reste dans l'éditeur. */
function PopupList({
  id,
  popup,
  selected,
  label,
}: {
  id: string;
  popup: Popup;
  selected: number;
  label: string;
}) {
  const { rect } = popup;
  // Au-dessus du texte s'il est trop bas dans la fenêtre.
  const above = !!rect && rect.bottom + 260 > window.innerHeight;
  const pick = (choice: Choice) => popup.pick(choice);
  return (
    <ul
      role="listbox"
      id={id}
      aria-label={label}
      className="fixed z-50 max-h-60 w-64 overflow-auto rounded-md border border-border bg-bg-raised p-1 shadow-raised"
      style={{
        left: Math.min(rect?.left ?? 0, window.innerWidth - 264),
        ...(above
          ? { bottom: window.innerHeight - (rect?.top ?? 0) + 4 }
          : { top: (rect?.bottom ?? 0) + 4 }),
      }}
    >
      {popup.items.map((choice, index) => (
        <li
          key={choice.id}
          id={`${id}-${index}`}
          role="option"
          aria-selected={index === selected}
          className="flex h-row cursor-pointer items-center gap-2 rounded-sm px-2 hover:bg-bg-hover aria-selected:bg-bg-selected"
          onMouseDown={(e) => {
            e.preventDefault();
            pick(choice);
          }}
        >
          {choice.icon && <Icon name={choice.icon} className="text-fg-muted" />}
          <span className="truncate">{choice.label}</span>
        </li>
      ))}
    </ul>
  );
}
