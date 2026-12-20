import type { Transport } from "@u-fetch/ui";
import { Channel } from "@tauri-apps/api/core";
import { commands, type Effective } from "./bindings";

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
  settingsGet: commands.settingsGet,
  settingsSchema: commands.settingsSchema,
  settingsSet: commands.settingsSet,
  settingsReset: commands.settingsReset,
  settingsImport: commands.settingsImport,
  settingsExport: commands.settingsExport,
  onSettingsChanged: async (listener) => {
    const channel = new Channel<Effective>();
    channel.onmessage = listener;
    await commands.settingsWatch(channel);
  },
};
