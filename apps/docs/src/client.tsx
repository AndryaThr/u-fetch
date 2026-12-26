import { hydrateRoot } from "react-dom/client";
import type { ComponentType } from "react";
import "./style.css";
import { enhance } from "./enhance";
import { ISLANDS, type IslandName } from "./islands";
import { countDownloads, measure } from "./measure";

for (const element of document.querySelectorAll<HTMLElement>("[data-island]")) {
  const Part = ISLANDS[element.dataset.island as IslandName] as unknown as ComponentType<object>;
  hydrateRoot(element, <Part {...(JSON.parse(element.dataset.props!) as object)} />);
}
enhance();
measure();
void countDownloads();
const form = document.querySelector<HTMLFormElement>("form#feedback");
if (form) void import("./send").then(({ feedbackForm }) => feedbackForm(form));
