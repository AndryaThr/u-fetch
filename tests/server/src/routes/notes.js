import { badRequest, HttpError, intParam, sendJson } from "../http.js";

const SEED = [
  { title: "Lire la documentation", tags: ["aide"], done: true },
  { title: "Créer une première requête", tags: ["aide", "http"], done: false },
  { title: "Écrire un test", tags: ["scripts"], done: false },
];

/** Notes de départ : les mêmes après chaque réinitialisation. */
export const seedNotes = () => new Map(SEED.map((note, index) => [index + 1, note]));

const FIELDS = {
  title: (v) => typeof v === "string" && v.trim() !== "" && v.length <= 200,
  tags: (v) => Array.isArray(v) && v.length <= 20 && v.every((tag) => typeof tag === "string"),
  done: (v) => typeof v === "boolean",
};

function parse(ctx, partial) {
  let value;
  try {
    value = JSON.parse(ctx.body.toString("utf8"));
  } catch {
    throw badRequest("body JSON invalide");
  }
  if (value === null || typeof value !== "object" || Array.isArray(value)) {
    throw badRequest("objet JSON attendu");
  }
  for (const [key, field] of Object.entries(value)) {
    if (!Object.hasOwn(FIELDS, key)) throw badRequest(`champ inconnu : ${key}`);
    if (!FIELDS[key](field)) throw badRequest(`valeur invalide pour ${key}`);
  }
  if (!partial && value.title === undefined) throw badRequest("title est obligatoire");
  return value;
}

function find(ctx) {
  const id = intParam("id", ctx.params.id, 1, Number.MAX_SAFE_INTEGER);
  const note = ctx.state.notes.get(id);
  if (!note) throw new HttpError(404, "not-found", `note ${id} inconnue`);
  return { id, note };
}

/** CRUD ouvert à tous, sans authentification (plan 78). */
export function notesRoutes(router) {
  const store = (ctx, id, note, status = 200) => {
    ctx.state.notes.set(id, note);
    sendJson(ctx.res, status, { id, ...note }, status === 201 ? { location: `/notes/${id}` } : {});
  };
  router
    .add("GET", "/notes", "Notes, sans authentification (?q=, ?tag=, ?done=)", (ctx) => {
      const q = ctx.url.searchParams;
      const text = q.get("q")?.toLowerCase();
      const notes = [...ctx.state.notes]
        .map(([id, note]) => ({ id, ...note }))
        .filter((note) => !text || note.title.toLowerCase().includes(text))
        .filter((note) => !q.get("tag") || note.tags.includes(q.get("tag")))
        .filter((note) => !q.get("done") || String(note.done) === q.get("done"));
      sendJson(ctx.res, 200, { total: notes.length, notes });
    })
    .add("POST", "/notes", "Crée une note : { title, tags, done }", (ctx) => {
      const note = { tags: [], done: false, ...parse(ctx, false) };
      if (ctx.state.notes.size >= 1000) throw new HttpError(409, "full", "1 000 notes au plus");
      store(ctx, ctx.state.nextNoteId++, note, 201);
    })
    .add("GET", "/notes/:id", "Une note", (ctx) => {
      const { id, note } = find(ctx);
      sendJson(ctx.res, 200, { id, ...note });
    })
    .add("PUT", "/notes/:id", "Remplace une note", (ctx) => {
      store(ctx, find(ctx).id, { tags: [], done: false, ...parse(ctx, false) });
    })
    .add("PATCH", "/notes/:id", "Modifie une note", (ctx) => {
      const { id, note } = find(ctx);
      store(ctx, id, { ...note, ...parse(ctx, true) });
    })
    .add("DELETE", "/notes/:id", "Supprime une note : 204", (ctx) => {
      ctx.state.notes.delete(find(ctx).id);
      ctx.res.writeHead(204).end();
    });
}
