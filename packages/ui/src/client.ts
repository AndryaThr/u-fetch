import { createCommands, type Invoke } from "./bindings";
import type { Transport } from "./transport";

/** Ce qu'un hôte fournit : l'appel d'une commande et la lecture des réponses. */
export interface Core {
  /** Un argument fonction reçoit les messages d'un flux. */
  invoke: Invoke;
  readBody: Transport["readBody"];
  frame: Transport["frame"];
  essential?: Transport["essential"];
  native?: Transport["native"];
  freeSpace?: Transport["freeSpace"];
}

const ignore = () => {};

/**
 * Transport complet au-dessus d'un cœur. L'annotation fait échouer `tsc` si les
 * commandes générées depuis Rust et `Transport` divergent.
 */
export function createTransport({
  invoke,
  readBody,
  frame,
  essential,
  native,
  freeSpace,
}: Core): Transport {
  const commands = createCommands(invoke);
  return {
    ...commands,
    readBody,
    frame,
    essential,
    native,
    freeSpace,
    onSettingsChanged: async (listener) => {
      await commands.settingsWatch(listener);
    },
    onThemesChanged: async (listener) => {
      await commands.themesWatch(listener);
    },
    onAgentEvent: commands.agentServerWatch,
    onGitAsk: commands.gitAskWatch,
    assistantApply: async (collectionId, path, content) => {
      await commands.assistantApply(collectionId, path, content);
    },
    realtimeClose: async (session, code, reason) => {
      await commands.realtimeClose(session, code, reason);
    },
    loadDelete: async (collectionId, path) => {
      await commands.loadDelete(collectionId, path);
    },
    watchStop: async (watchId) => {
      await commands.watchStop(watchId);
    },
    codegen: (collectionId, path, request, generator, options) =>
      commands.codegen(collectionId, path, request, generator, options ?? null),
    requestSend: (collectionId, path, request, save, onEvent, onScripts) =>
      commands.requestSend(collectionId, path, request, save, onEvent, onScripts ?? ignore),
    oauthTokenObtain: (collectionId, path, request, page, onProgress) =>
      commands.oauthTokenObtain(collectionId, path, request, page.done, page.failed, onProgress),
    watchHistory: (collectionId, target, limit) =>
      commands.watchHistory(collectionId, target, limit ?? null),
  };
}
