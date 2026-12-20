import type { Transport } from "@u-fetch/ui";
import { Channel } from "@tauri-apps/api/core";
import { commands, type CloneProgress, type Effective } from "./bindings";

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
  collectionsList: commands.collectionsList,
  collectionCreate: commands.collectionCreate,
  collectionClone: (url, parent, onProgress) =>
    commands.collectionClone(url, parent, progressChannel(onProgress)),
  collectionCloneCancel: commands.collectionCloneCancel,
  collectionAdd: commands.collectionAdd,
  collectionUnpushed: commands.collectionUnpushed,
  collectionRemove: commands.collectionRemove,
  collectionRelocate: commands.collectionRelocate,
  collectionSet: commands.collectionSet,
  favoriteToggle: commands.favoriteToggle,
  favoritesList: commands.favoritesList,
  favoritesReorder: commands.favoritesReorder,
  recentsList: commands.recentsList,
  collectionOpened: commands.collectionOpened,
  collectionsExport: commands.collectionsExport,
  collectionsImport: (yaml, onProgress) =>
    commands.collectionsImport(yaml, progressChannel(onProgress)),
  uiStateGet: commands.uiStateGet,
  uiStateSet: commands.uiStateSet,
  pickFolder: commands.pickFolder,
  saveText: commands.saveText,
};

function progressChannel(listener: (progress: CloneProgress) => void) {
  const channel = new Channel<CloneProgress>();
  channel.onmessage = listener;
  return channel;
}
