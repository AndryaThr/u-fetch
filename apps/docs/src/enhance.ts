// Confort de lecture, ajouté au HTML déjà lisible : copie, onglets, sommaire, étapes.
import { TEXT, type Lang } from "./text";

const all = <E extends HTMLElement>(selector: string, root: ParentNode = document) => [
  ...root.querySelectorAll<E>(selector),
];
const text = () => TEXT[document.documentElement.lang as Lang].docs;

/** Copie, et le dit dans le bouton pendant deux secondes. */
async function copy(button: HTMLElement, content: string) {
  await navigator.clipboard.writeText(content);
  const label = button.querySelector<HTMLElement>("[data-label]");
  const before = label?.textContent ?? button.getAttribute("aria-label")!;
  const say = (words: string) => {
    if (label) label.textContent = words;
    else button.setAttribute("aria-label", words);
    button.toggleAttribute("data-done", words !== before);
  };
  say(text().copied);
  setTimeout(() => say(before), 2000);
}

function code() {
  for (const button of all("[data-copy]")) {
    button.hidden = false;
    button.onclick = () =>
      void copy(button, button.closest("figure")!.querySelector("code")!.textContent!);
  }
  for (const button of all("[data-copy-page]"))
    button.onclick = async () => copy(button, await (await fetch(button.dataset.copyPage!)).text());
  for (const popup of all<HTMLDetailsElement>("details.popup")) {
    addEventListener("click", ({ target }) => {
      if (!popup.contains(target as Node)) popup.open = false;
    });
    popup.onkeydown = ({ key }) => {
      if (key !== "Escape") return;
      popup.open = false;
      popup.querySelector("summary")!.focus();
    };
  }
}

/** Sections titrées changées en onglets ; le système du visiteur s'ouvre en premier. */
function tabs() {
  let id = 0;
  for (const group of all("[data-tabs]")) {
    const panels = all(":scope > section", group);
    const list = document.createElement("div");
    list.setAttribute("role", "tablist");
    const buttons = panels.map((panel) => {
      const title = panel.querySelector<HTMLElement>(".tab-title")!;
      const button = document.createElement("button");
      button.type = "button";
      button.role = "tab";
      button.id = `tab-${++id}`;
      button.textContent = title.textContent;
      title.remove();
      panel.id = `panel-${id}`;
      panel.role = "tabpanel";
      panel.setAttribute("aria-labelledby", button.id);
      button.setAttribute("aria-controls", panel.id);
      list.append(button);
      return button;
    });
    const show = (at: number) => {
      for (const [i, button] of buttons.entries()) {
        button.ariaSelected = String(i === at);
        button.tabIndex = i === at ? 0 : -1;
        panels[i]!.hidden = i !== at;
      }
    };
    for (const [i, button] of buttons.entries()) button.onclick = () => show(i);
    list.onkeydown = ({ key }) => {
      const step = { ArrowRight: 1, ArrowLeft: -1 }[key];
      if (!step) return;
      const next =
        (buttons.indexOf(document.activeElement as HTMLButtonElement) + step + buttons.length) %
        buttons.length;
      show(next);
      buttons[next]!.focus();
    };
    group.prepend(list);
    show(
      Math.max(
        0,
        buttons.findIndex((button) => button.textContent!.includes(system())),
      ),
    );
  }
}

const system = () => (/Linux|X11/.test(navigator.userAgent) ? "Linux" : "Windows");

/** Marque la section lue dans le sommaire. */
function toc() {
  const box = document.querySelector<HTMLDetailsElement>("[data-toc]");
  if (!box) return;
  const links = all<HTMLAnchorElement>("a", box);
  const targets = links.map((link) =>
    document.getElementById(decodeURIComponent(link.hash.slice(1))),
  );
  const mark = () => {
    const end = innerHeight + scrollY >= document.documentElement.scrollHeight - 2;
    const at = end
      ? links.length - 1
      : Math.max(
          0,
          targets.findLastIndex((one) => one!.getBoundingClientRect().top < 120),
        );
    for (const [i, link] of links.entries())
      if (i === at) link.setAttribute("aria-current", "true");
      else link.removeAttribute("aria-current");
  };
  addEventListener("scroll", mark, { passive: true });
  mark();
}

/** Étapes à cocher ; l'avancement est gardé dans ce navigateur. */
function steps() {
  const box = document.querySelector<HTMLElement>("[data-progress]");
  if (!box) return;
  const key = `u-fetch-steps:${box.dataset.progress}`;
  const boxes = all<HTMLInputElement>("[data-steps] input[type=checkbox]");
  const done = new Set<number>(JSON.parse(localStorage.getItem(key) ?? "[]"));
  const draw = () => {
    for (const [i, input] of boxes.entries()) {
      input.checked = done.has(i);
      input.closest("details")!.toggleAttribute("data-done", done.has(i));
    }
    box.querySelector("[data-count]")!.textContent = `${done.size} / ${boxes.length}`;
    box.querySelector("progress")!.value = done.size;
  };
  for (const [i, input] of boxes.entries()) {
    input.onchange = () => {
      if (input.checked) done.add(i);
      else done.delete(i);
      localStorage.setItem(key, JSON.stringify([...done]));
      draw();
      // Une étape faite se replie et la suivante arrive sous les yeux.
      if (input.checked) {
        const step = input.closest("details")!;
        step.open = false;
        step.querySelector("summary")!.focus();
      }
    };
  }
  box.querySelector<HTMLElement>("[data-reset]")!.onclick = () => {
    done.clear();
    localStorage.removeItem(key);
    for (const input of boxes) input.closest("details")!.open = true;
    draw();
  };
  box.hidden = false;
  draw();
}

/** Colonne de navigation repliable, et page en cours amenée à l'écran. */
function menu() {
  const button = document.querySelector<HTMLElement>("[data-collapse]");
  if (!button) return;
  const docs = button.closest<HTMLElement>(".docs")!;
  const [hide, show] = [button.title, button.dataset.expand!];
  const set = (closed: boolean) => {
    docs.toggleAttribute("data-closed", closed);
    button.ariaExpanded = String(!closed);
    button.title = button.ariaLabel = closed ? show : hide;
  };
  button.hidden = false;
  button.onclick = () => {
    const closed = !docs.hasAttribute("data-closed");
    localStorage.setItem("u-fetch-menu", closed ? "closed" : "open");
    set(closed);
  };
  set(localStorage.getItem("u-fetch-menu") === "closed");
  const column = document.querySelector<HTMLElement>(".docs-menu")!;
  const current = column.querySelector<HTMLElement>("[aria-current]");
  if (current && column.scrollHeight > column.clientHeight)
    column.scrollTop = current.offsetTop - column.clientHeight / 2;
}

function top() {
  const link = document.querySelector<HTMLElement>("[data-top]");
  if (!link) return;
  const draw = () => (link.hidden = scrollY < 800);
  link.onclick = (event) => {
    event.preventDefault();
    scrollTo({ top: 0 });
    document.querySelector<HTMLElement>("header a")!.focus({ preventScroll: true });
  };
  addEventListener("scroll", draw, { passive: true });
  draw();
}

/** Téléchargements : le système du visiteur passe en premier. */
function downloads() {
  for (const grid of all("[data-systems]")) {
    const mine = grid.querySelector<HTMLElement>(`[data-system=${system().toLowerCase()}]`);
    if (!mine) continue;
    mine.querySelector<HTMLElement>("[data-yours]")!.hidden = false;
    grid.prepend(mine);
  }
}

export function enhance() {
  code();
  tabs();
  toc();
  steps();
  menu();
  top();
  downloads();
}
