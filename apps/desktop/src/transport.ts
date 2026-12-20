import type { Transport } from "@u-fetch/ui";
import { commands } from "./bindings";

/**
 * Transport de l'app desktop : l'IPC Tauri, par les commandes générées depuis
 * Rust. L'annotation `Transport` fait échouer `tsc` si les deux divergent.
 */
export const tauriTransport: Transport = {
  appInfo: commands.appInfo,
  uiReady: commands.uiReady,
  systemFonts: commands.systemFonts,
  paletteSearch: commands.paletteSearch,
  openWindow: commands.openWindow,
};
