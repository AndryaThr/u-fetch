import { Extension, type Editor, type Range } from "@tiptap/core";
import { PluginKey } from "@tiptap/pm/state";
import Suggestion, { type SuggestionProps } from "@tiptap/suggestion";
import type { IconName } from "../icons";

/** Choix proposé pendant la frappe. */
export interface Choice {
  id: string;
  label: string;
  hint?: string;
  icon?: IconName;
  /** Remplace ce qui a été tapé. */
  run(editor: Editor, range: Range): void;
}

/** Signes qui ouvrent une liste : bloc, personne, élément, variable. */
export type Trigger = "/" | "@" | "#" | "{{";
export type Choices = (trigger: Trigger, query: string, editor: Editor) => Choice[];

export interface Popup {
  items: Choice[];
  /** Place du texte tapé, dans la fenêtre. */
  rect: DOMRect | null;
  pick(choice: Choice): void;
}
export interface PopupHost {
  choices: Choices;
  show(popup: Popup | undefined): void;
  /** Touche pendant que la liste est ouverte ; vrai si elle l'a prise. */
  onKey(event: KeyboardEvent): boolean;
}

/** Listes qui s'ouvrent pendant la frappe ; l'affichage revient à l'appelant. */
export const suggestions = (host: PopupHost) =>
  Extension.create({
    name: "suggestions",
    addProseMirrorPlugins() {
      const { editor } = this;
      return (["/", "@", "#", "{{"] as const).map((trigger) => {
        const show = (props: SuggestionProps<Choice, Choice>) =>
          host.show(
            props.items.length
              ? {
                  items: props.items,
                  rect: props.clientRect?.() ?? null,
                  pick: props.command,
                }
              : undefined,
          );
        return Suggestion<Choice, Choice>({
          editor,
          char: trigger,
          pluginKey: new PluginKey(`suggest ${trigger}`),
          allowSpaces: trigger === "#" || trigger === "@",
          // Une variable s'écrit aussi au milieu d'un mot ou d'une adresse.
          allowedPrefixes: trigger === "{{" ? null : [" "],
          startOfLine: trigger === "/",
          allow: ({ state, range }) => !state.doc.resolve(range.from).parent.type.spec.code,
          items: ({ query }) => host.choices(trigger, query, editor),
          command: ({ editor, range, props }) => props.run(editor, range),
          render: () => ({
            onStart: show,
            onUpdate: show,
            onKeyDown: ({ event }) => host.onKey(event),
            onExit: () => host.show(undefined),
          }),
        });
      });
    },
  });
