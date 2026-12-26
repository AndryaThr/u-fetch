import type { NoteHead, NoteView } from "../bindings";

export const seenKey = (collectionId: string) => `seen:${collectionId}`;

/** Notes ouvertes d'un élément (`item` absent : de tout le projet), réponses exclues. */
export function openNotes(heads: readonly NoteHead[], item?: string): number {
  return heads.filter(
    (note) => !note.replyTo && !note.resolved && (item === undefined || note.item === item),
  ).length;
}

/** Notes arrivées depuis la dernière lecture ; rien tant que ce projet n'a jamais été lu. */
export function unseen(heads: readonly { id: string }[], seen?: readonly string[]): string[] {
  if (!seen) return [];
  const known = new Set(seen);
  return heads.filter((note) => !known.has(note.id)).map((note) => note.id);
}

export interface Thread {
  note: NoteView;
  replies: NoteView[];
}

/** Fils, le plus récent en tête ; une réponse dont la note a disparu reste lisible seule. */
export function threads(notes: readonly NoteView[]): Thread[] {
  const roots = new Map(
    notes.filter((note) => !note.replyTo).map((note) => [note.id, { note, replies: [] } as Thread]),
  );
  for (const note of notes) {
    if (!note.replyTo) continue;
    const root = roots.get(note.replyTo);
    if (root) root.replies.push(note);
    else roots.set(note.id, { note, replies: [] });
  }
  return [...roots.values()].sort((a, b) => (a.note.id < b.note.id ? 1 : -1));
}
