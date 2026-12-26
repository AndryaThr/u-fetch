import { createSignal, type Accessor } from "../reactive";

/** Contenu d'un onglet. */
export type TabKind = "start" | "settings" | "collection" | "search" | "request" | "automation";

export interface Tab {
  /** Identité de ce qui est ouvert : rouvrir la même clé réactive l'onglet existant. */
  key: string;
  kind: TabKind;
  pinned: boolean;
  /** Aperçu temporaire : remplacé par le prochain aperçu, sauf s'il est gardé. */
  preview: boolean;
  /** Titre propre à l'élément ouvert (nom de collection) ; sinon celui du type. */
  title?: string;
}

export interface TabsState {
  tabs: Tab[];
  active?: string;
}

export interface Tabs {
  tabs: Accessor<readonly Tab[]>;
  active: Accessor<string | undefined>;
  open(tab: { key: string; kind: TabKind; title?: string }, options?: { preview?: boolean }): void;
  activate(key: string): void;
  close(key: string): void;
  /** Ferme tous les onglets, sauf les épinglés ; `side` : ceux d'un côté de `key`. */
  closeAll(): void;
  closeSide(key: string, side: "left" | "right"): void;
  closeOthers(key: string): void;
  /** Rouvre le dernier onglet fermé, à sa place. */
  reopen(): void;
  togglePin(key: string): void;
  /** Place `key` à la position de `target`, dans son groupe (épinglés ou non). */
  move(key: string, target: string): void;
  /** Décale d'un cran ; sans effet au bord de son groupe. */
  shift(key: string, step: 1 | -1): void;
  /** Transforme un aperçu en onglet normal. */
  keep(key: string): void;
  /** Onglet suivant (`+1`) ou précédent (`-1`), en boucle. */
  cycle(step: 1 | -1): void;
  snapshot(): TabsState;
}

const MAX_CLOSED = 20;

/** Épinglés d'abord, ordre relatif conservé. */
const ordered = (tabs: Tab[]) => [
  ...tabs.filter((t) => t.pinned),
  ...tabs.filter((t) => !t.pinned),
];

export function createTabs(initial: TabsState = { tabs: [] }): Tabs {
  const [tabs, setTabs] = createSignal<Tab[]>(ordered(initial.tabs));
  const [active, setActive] = createSignal<string | undefined>(
    initial.tabs.some((t) => t.key === initial.active) ? initial.active : initial.tabs[0]?.key,
  );
  const closed: { tab: Tab; index: number }[] = [];

  const remove = (keys: Set<string>) => {
    const list = tabs();
    const current = active();
    list.forEach((tab, index) => {
      if (keys.has(tab.key)) {
        closed.push({ tab, index });
        if (closed.length > MAX_CLOSED) closed.shift();
      }
    });
    const rest = list.filter((t) => !keys.has(t.key));
    setTabs(rest);
    if (current !== undefined && keys.has(current)) {
      // Voisin de droite, sinon de gauche.
      const index = list.findIndex((t) => t.key === current);
      const right = list.slice(index + 1).find((t) => !keys.has(t.key));
      const left = list
        .slice(0, index)
        .reverse()
        .find((t) => !keys.has(t.key));
      setActive((right ?? left)?.key);
    }
  };

  /** Un onglet épinglé ne se ferme qu'un par un. */
  const removeWhere = (chosen: (tab: Tab, index: number) => boolean) =>
    remove(
      new Set(
        tabs()
          .filter((t, index) => !t.pinned && chosen(t, index))
          .map((t) => t.key),
      ),
    );

  return {
    tabs,
    active,
    open(tab, options = {}) {
      const preview = options.preview ?? false;
      const list = tabs();
      const existing = list.find((t) => t.key === tab.key);
      if (existing) {
        if (existing.preview && !preview) this.keep(tab.key);
      } else {
        const next: Tab = { ...tab, pinned: false, preview };
        const previewIndex = preview ? list.findIndex((t) => t.preview) : -1;
        setTabs(
          previewIndex >= 0 ? list.map((t, i) => (i === previewIndex ? next : t)) : [...list, next],
        );
      }
      setActive(tab.key);
    },
    activate(key) {
      if (tabs().some((t) => t.key === key)) setActive(key);
    },
    close(key) {
      remove(new Set([key]));
    },
    closeAll() {
      removeWhere(() => true);
    },
    closeSide(key, side) {
      const at = tabs().findIndex((t) => t.key === key);
      removeWhere((_, index) => (side === "left" ? index < at : index > at));
    },
    closeOthers(key) {
      removeWhere((t) => t.key !== key);
      setActive(key);
    },
    reopen() {
      const last = closed.pop();
      if (!last) return;
      const list = [...tabs()];
      if (!list.some((t) => t.key === last.tab.key)) {
        list.splice(Math.min(last.index, list.length), 0, last.tab);
        setTabs(ordered(list));
      }
      setActive(last.tab.key);
    },
    togglePin(key) {
      setTabs((list) => {
        const tab = list.find((t) => t.key === key);
        if (!tab) return list;
        const changed = { ...tab, pinned: !tab.pinned, preview: false };
        const rest = list.filter((t) => t.key !== key);
        const pinned = rest.filter((t) => t.pinned);
        const others = rest.filter((t) => !t.pinned);
        // Épinglé : en fin des épinglés ; désépinglé : en tête des autres.
        return [...pinned, changed, ...others];
      });
    },
    move(key, target) {
      setTabs((list) => {
        const from = list.findIndex((t) => t.key === key);
        const to = list.findIndex((t) => t.key === target);
        if (from < 0 || to < 0 || from === to || list[from]!.pinned !== list[to]!.pinned)
          return list;
        const next = [...list];
        next.splice(to, 0, ...next.splice(from, 1));
        return next;
      });
    },
    shift(key, step) {
      const list = tabs();
      const next = list[list.findIndex((t) => t.key === key) + step];
      if (next) this.move(key, next.key);
    },
    keep(key) {
      setTabs((list) => list.map((t) => (t.key === key ? { ...t, preview: false } : t)));
    },
    cycle(step) {
      const list = tabs();
      if (list.length === 0) return;
      const index = list.findIndex((t) => t.key === active());
      setActive(list[(index + step + list.length) % list.length]!.key);
    },
    snapshot: () => ({ tabs: tabs().map((t) => ({ ...t })), active: active() }),
  };
}
