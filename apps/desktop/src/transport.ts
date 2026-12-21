import type { Transport } from "@u-fetch/ui";
import { Channel } from "@tauri-apps/api/core";
import {
  commands,
  type CloneProgress,
  type Effective,
  type SearchHit,
  type TreeSnapshot,
} from "./bindings";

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
    commands.collectionClone(url, parent, channelOf<CloneProgress>(onProgress)),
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
    commands.collectionsImport(yaml, channelOf<CloneProgress>(onProgress)),
  uiStateGet: commands.uiStateGet,
  uiStateSet: commands.uiStateSet,
  pickFolder: commands.pickFolder,
  saveText: commands.saveText,
  collectionOpen: (id, onTree) => commands.collectionOpen(id, channelOf<TreeSnapshot>(onTree)),
  itemCreate: commands.itemCreate,
  itemRename: commands.itemRename,
  itemDuplicate: commands.itemDuplicate,
  itemDelete: commands.itemDelete,
  itemMove: commands.itemMove,
  search: (query, collectionId, onHit) =>
    commands.search(query, collectionId, channelOf<SearchHit>(onHit)),
  searchCancel: commands.searchCancel,
  requestRead: commands.requestRead,
  requestSave: commands.requestSave,
  requestImplicitHeaders: commands.requestImplicitHeaders,
  requestSend: (collectionId, path, request, onEvent) =>
    commands.requestSend(collectionId, path, request, channelOf(onEvent)),
  requestCancel: commands.requestCancel,
  codegen: commands.codegen,
  responseJsonpath: commands.responseJsonpath,
  responseTable: commands.responseTable,
  responseLines: commands.responseLines,
  responseGraphql: commands.responseGraphql,
  graphqlSchema: commands.graphqlSchema,
  graphqlValidate: commands.graphqlValidate,
  graphqlSaveSchema: commands.graphqlSaveSchema,
  responseSave: commands.responseSave,
  historyQuery: commands.historyQuery,
  historyGet: commands.historyGet,
  historyClear: commands.historyClear,
  historyReplay: (collectionId, id, mode, onEvent) =>
    commands.historyReplay(collectionId, id, mode, channelOf(onEvent)),
  historySave: commands.historySave,
  historyDiff: commands.historyDiff,
  cookiesList: commands.cookiesList,
  cookieSet: commands.cookieSet,
  cookieDelete: commands.cookieDelete,
  cookiesClear: commands.cookiesClear,
  cookiesImport: commands.cookiesImport,
  cookiesExport: commands.cookiesExport,
  gitOverview: commands.gitOverview,
  gitStatus: commands.gitStatus,
  gitLog: commands.gitLog,
  gitGraph: commands.gitGraph,
  gitCommitDiff: commands.gitCommitDiff,
  gitBranches: commands.gitBranches,
  gitStage: commands.gitStage,
  gitUnstage: commands.gitUnstage,
  gitDiscard: commands.gitDiscard,
  gitCommit: commands.gitCommit,
  gitSwitch: commands.gitSwitch,
  gitBranchCreate: commands.gitBranchCreate,
  gitBranchDelete: commands.gitBranchDelete,
  gitMerge: commands.gitMerge,
  gitFetch: commands.gitFetch,
  gitPull: commands.gitPull,
  gitPush: commands.gitPush,
  gitStashPush: commands.gitStashPush,
  gitStashPop: commands.gitStashPop,
  gitStashDrop: commands.gitStashDrop,
  requestAuth: commands.requestAuth,
  resolvePreview: commands.resolvePreview,
  environmentsList: commands.environmentsList,
  environmentActivate: commands.environmentActivate,
  environmentSave: commands.environmentSave,
  environmentDelete: commands.environmentDelete,
  variableSetCurrent: commands.variableSetCurrent,
  globalSet: commands.globalSet,
  globalDelete: commands.globalDelete,
  collectionLint: commands.collectionLint,
  secretSet: commands.secretSet,
  secretDelete: commands.secretDelete,
  secretStatus: commands.secretStatus,
  teamState: commands.teamState,
  teamRecipientAdd: commands.teamRecipientAdd,
  teamRecipientRemove: commands.teamRecipientRemove,
  teamSecretSet: commands.teamSecretSet,
};

function channelOf<T>(listener: (message: T) => void) {
  const channel = new Channel<T>();
  channel.onmessage = listener;
  return channel;
}
