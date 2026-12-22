import { mount } from "@u-fetch/ui";
import "@u-fetch/ui/styles.css";
import { tauriTransport } from "./transport";

mount(document.getElementById("root")!, tauriTransport);
