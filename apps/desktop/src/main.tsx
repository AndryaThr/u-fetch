import { mount } from "@u-fetch/ui";
import { tauriTransport } from "./transport";

mount(document.getElementById("root")!, tauriTransport);
