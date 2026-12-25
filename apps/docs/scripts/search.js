// Recherche dans la documentation : index par langue, lu au premier usage.
const input = document.querySelector("search input");
const list = document.querySelector("search ul");
let index;

const fold = (text) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

function load() {
  index ??= fetch(input.dataset.index)
    .then((response) => response.json())
    .then((entries) =>
      entries.map(([page, title, url, text]) => ({
        page,
        title,
        url,
        text,
        heading: fold(`${page} ${title}`),
        content: fold(text),
      })),
    );
  return index;
}

function show(entries) {
  list.replaceChildren(
    ...entries.map(({ page, title, url, text }) => {
      const item = document.createElement("li");
      const link = document.createElement("a");
      link.href = url;
      link.textContent = title;
      const note = document.createElement("small");
      note.textContent = page === title ? text.slice(0, 90) : page;
      item.append(link, note);
      return item;
    }),
  );
  if (!entries.length) {
    const item = document.createElement("li");
    item.textContent = input.dataset.none;
    list.append(item);
  }
  list.hidden = false;
}

async function search() {
  const words = fold(input.value).split(/\s+/).filter(Boolean);
  if (!words.length) {
    list.hidden = true;
    return;
  }
  const found = [];
  for (const entry of await load()) {
    let score = 0;
    for (const word of words) {
      if (entry.heading.includes(word)) score += 10;
      else if (entry.content.includes(word)) score += 1;
      else {
        score = 0;
        break;
      }
    }
    if (score) found.push([score, entry]);
  }
  show(
    found
      .sort((a, b) => b[0] - a[0])
      .slice(0, 10)
      .map(([, entry]) => entry),
  );
}

input.addEventListener("focus", load);
input.addEventListener("input", search);
document.querySelector("search").addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  list.hidden = true;
  input.focus();
});
const menu = document.querySelector(".menu");
if (menu && matchMedia("(max-width: 52rem)").matches) menu.open = false;
