import type {
  Added,
  AgentCall,
  AgentEvent,
  AgentServer,
  AppInfo,
  ArchivedSession,
  AssistantOutcome,
  AssistantStatus,
  AutoEvent,
  AutomationAction,
  AutomationReport,
  AutomationStart,
  BodyFormat,
  BranchRow,
  CaptureDetail,
  CapturePage,
  CaptureQuery,
  CaptureStatus,
  Change,
  CloneProgress,
  CodegenGenerator,
  CodegenOptions,
  CollectionInfo,
  CommitRow,
  ConflictFile,
  Converted,
  CookieDraft,
  CookieView,
  DesktopOnly,
  Diagnostic,
  DiffSummary,
  Effective,
  EffectiveAuth,
  EntryKind,
  EnvironmentsState,
  Event as RealtimeEvent,
  ExecEvent,
  ExportWritten,
  FeedbackDraft,
  FeedbackReceipt,
  FeedbackTechnical,
  FieldVersion,
  FilePatch,
  FileStatus,
  FileVersion,
  Finding,
  GitAsk,
  GitOverview,
  GlobalVariable,
  GraphPage,
  GraphqlDiagnostic,
  GraphqlEdit,
  GraphqlParts,
  GraphqlSelection,
  GrpcMessage,
  GrpcService,
  HistoryDetail,
  HistoryQuery,
  HistoryRow,
  ImplicitHeader,
  ImportApplied,
  ImportReport,
  ImportSummary,
  Inspection,
  ItemComparison,
  ItemContext,
  ItemDiff,
  ItemRef,
  JsonValue,
  Layer,
  LinesInfo,
  LiveUpdate,
  LoadComparison,
  LoadEvent,
  LoadState,
  Match,
  Matches,
  MatrixEvent,
  MockRequest,
  MockStatus,
  NoteEdit,
  NoteView,
  OAuthProgress,
  OAuthTokenInfo,
  PagePreview,
  PathCheck,
  PluginChoice,
  PluginInfo,
  PluginOffer,
  RebasePreview,
  ReflogEntry,
  RemoteRow,
  ReplaceApplied,
  ReplacePreview,
  RepoExtras,
  ResetMode,
  Resolution,
  ResponseRef,
  RestorePreview,
  Resumable,
  RunData,
  RunEvent,
  RunRequest,
  ScanReport,
  ScriptConverted,
  ScriptDiagnostic,
  ScriptReport,
  SearchHit,
  SequenceRow,
  SoapDescription,
  SoapDiagnostic,
  SoapHint,
  SpecChange,
  SpecKey,
  SpecReport,
  Specs,
  SpecSynced,
  SpecUpdate,
  StashRow,
  StepResponse,
  TablePage,
  TagRow,
  TeamState,
  TemplatePreview,
  Theme,
  ThemeInfo,
  TodoItem,
  TreeSnapshot,
  Usage,
  WatchEvent,
  WatchRecord,
  WatchRun,
  WatchTarget,
  XmlResponse,
} from "./bindings";

/**
 * Seule interface entre l'UI et le cœur. L'UI n'importe jamais Tauri : chaque
 * hôte (desktop par l'IPC Tauri, puis Worker WASM et agent local pour le web)
 * fournit sa propre implémentation.
 */
export interface Transport {
  /** Version web réduite (plan 83) : l'interface ne montre que l'essentiel. */
  essential?: boolean;
  /** L'hôte ouvre les fenêtres de choix du système et l'explorateur ; un navigateur, non. */
  native?: boolean;
  /** Place libre, en octets, quand les réponses vont dans le stockage du navigateur. */
  freeSpace?(): Promise<number | undefined>;
  appInfo(): Promise<AppInfo>;
  /** Informations techniques qu'un feedback peut joindre ; `null` s'il est caché ici. */
  feedbackInfo(language: string): Promise<FeedbackTechnical | null>;
  /** Textes du feedback qui ressemblent à un secret. */
  feedbackCheck(draft: FeedbackDraft): Promise<Finding[]>;
  /** Envoie un feedback ; seul le bouton « Envoyer » l'appelle. */
  feedbackSend(draft: FeedbackDraft, elapsed: number): Promise<FeedbackReceipt>;
  /** Signale que l'interface est affichée et interactive (mesure du démarrage, plan 05). */
  uiReady(): Promise<void>;
  /** Familles de polices installées, uniques et triées. */
  systemFonts(): Promise<string[]>;
  /** Classe `items` selon `query` (recherche floue du cœur), meilleur d'abord. */
  paletteSearch(query: string, items: string[]): Promise<Match[]>;
  /** Ouvre une nouvelle fenêtre, avec une collection si `collection` est donné ; rejette avec une `CoreError`. */
  openWindow(collection: string | null): Promise<null>;
  /** Paramètres effectifs (plan 09). */
  settingsGet(): Promise<Effective>;
  /** JSON Schema des paramètres, source du formulaire. */
  settingsSchema(): Promise<string>;
  settingsSet(scope: Layer, path: string, value: unknown): Promise<Effective>;
  settingsReset(scope: Layer, path: string | null): Promise<Effective>;
  settingsImport(yaml: string): Promise<Effective>;
  settingsExport(scope: Layer): Promise<string>;
  /** Appelle `listener` à chaque modification du fichier de paramètres. */
  onSettingsChanged(listener: (effective: Effective) => void): Promise<void>;

  // Serveur MCP de l'application (plan 52).
  /** Met le serveur en accord avec les paramètres ; `null` : éteint. */
  agentServerSync(): Promise<AgentServer | null>;
  onAgentEvent(listener: (event: AgentEvent) => void): Promise<void>;
  agentServerAnswer(id: string, allow: boolean): Promise<null | void>;
  agentCalls(collectionId: string): Promise<AgentCall[]>;

  // Assistant IA local (plan 63). Désactivé par défaut (assistant.enabled).
  /** État lu sans appel réseau : activation, modèle, présence de la clé. */
  assistantStatus(collectionId: string): Promise<AssistantStatus>;
  /** Envoie un tour ; les propositions d'écriture ne sont pas encore appliquées. */
  assistantSend(
    collectionId: string,
    prompt: string,
    context: string | null,
  ): Promise<AssistantOutcome>;
  /** Applique une proposition après relecture et confirmation. */
  assistantApply(collectionId: string, path: string, content: string): Promise<void>;

  // Serveur de mock (plan 55) : un seul à la fois, il survit à la fermeture du dialogue.
  /** Démarre le mock de la collection ; celui d'une autre est arrêté. */
  mockStart(
    collectionId: string,
    port: number | null,
    host: string | null,
    record: string | null,
  ): Promise<MockStatus>;
  mockStop(): Promise<unknown>;
  /** Serveur en marche, `null` s'il est arrêté. */
  mockInfo(): Promise<MockStatus | null>;
  /** Requêtes reçues, la plus récente d'abord. */
  mockRequests(limit: number | null): Promise<MockRequest[]>;

  // Proxy de capture (plan 61) : un seul, il survit à la fermeture du dialogue.
  captureStatus(): Promise<CaptureStatus>;
  captureStart(): Promise<CaptureStatus>;
  /** Arrête le proxy ; les échanges restent. */
  captureStop(): Promise<CaptureStatus>;
  /** `null` si rien n'a changé depuis la révision `known`. */
  captureList(query: CaptureQuery, known: number | null): Promise<CapturePage | null>;
  captureDetail(id: number): Promise<CaptureDetail>;
  captureClear(): Promise<unknown>;
  /** Aperçu de l'import des échanges ; `importApply` l'écrit. */
  captureImport(ids: number[]): Promise<ImportSummary>;
  /** Demande où écrire le HAR ; `false` si l'utilisateur annule. */
  captureExport(ids: number[]): Promise<boolean>;
  captureCaSave(): Promise<boolean>;
  /** Fait confiance à l'autorité dans tout le système : action explicite seulement. */
  captureCaInstall(): Promise<CaptureStatus>;
  captureCaUninstall(): Promise<CaptureStatus>;

  // Plugins WebAssembly (plan 64). `inCollection` et les listes sont ceux de la collection.
  pluginsList(collectionId: string): Promise<PluginInfo[]>;
  /** Fait choisir un paquet et dit ce qu'il demande ; `null` si l'utilisateur annule. */
  pluginPick(folder: boolean): Promise<PluginOffer | null>;
  /** Installe le paquet choisi avec les permissions accordées. */
  pluginInstall(collectionId: string, granted: string[]): Promise<PluginInfo[]>;
  pluginEnable(
    collectionId: string,
    id: string,
    everywhere: boolean,
    enabled: boolean,
  ): Promise<PluginInfo[]>;
  pluginUninstall(collectionId: string, id: string): Promise<PluginInfo[]>;
  /** Formats d'export ajoutés par les plugins actifs. */
  pluginExporters(collectionId: string): Promise<PluginChoice[]>;

  // Schémas de couleurs (plan 10).
  /** Schémas intégrés et personnalisés, sans leurs couleurs. */
  themesList(): Promise<ThemeInfo[]>;
  /** Schéma résolu (`extends` appliqué) ; rejette avec une `CoreError`. */
  themeGet(name: string): Promise<Theme>;
  /** Écrit un schéma utilisateur `<config>/themes/<name>.yaml`. */
  themeSave(name: string, theme: Theme): Promise<ThemeInfo>;
  /** Supprime un schéma utilisateur. */
  themeDelete(name: string): Promise<null>;
  /** Texte YAML canonique d'un schéma résolu. */
  themeExport(name: string): Promise<string>;
  /** Importe un thème VS Code (JSON/JSONC) sans l'enregistrer. */
  themeImportVscode(json: string): Promise<Theme>;
  /** JSON Schema des schémas de couleurs, pour l'éditeur. */
  themeSchema(): Promise<string>;
  /** Appelle `listener` à chaque changement du dossier `<config>/themes`. */
  onThemesChanged(listener: (themes: ThemeInfo[]) => void): Promise<void>;

  // Gestionnaire de collections (plan 11). Les erreurs sont des `CoreError`.
  collectionsList(): Promise<CollectionInfo[]>;
  /** Crée `name` dans `parent` (`null` : `general.collections.defaultFolder`). */
  collectionCreate(parent: string | null, name: string): Promise<Added>;
  collectionClone(
    url: string,
    parent: string | null,
    onProgress: (progress: CloneProgress) => void,
  ): Promise<Added>;
  /** Annule le clone ou l'import en cours. */
  collectionCloneCancel(): Promise<void>;
  collectionAdd(path: string): Promise<Added>;
  /** Vrai si supprimer les fichiers perdrait du travail non poussé. */
  collectionUnpushed(id: string): Promise<boolean>;
  collectionRemove(id: string, deleteFiles: boolean): Promise<null>;
  collectionRelocate(id: string, path: string): Promise<CollectionInfo>;
  collectionSet(
    id: string,
    color: string | null,
    tags: string[],
    archived: boolean,
  ): Promise<CollectionInfo>;
  /** Approuve (ou non) l'exécution des scripts d'une collection. */
  collectionTrust(id: string, trusted: boolean): Promise<CollectionInfo>;
  /** Ajoute ou retire un favori ; renvoie le nouvel état. */
  favoriteToggle(item: ItemRef): Promise<boolean>;
  favoritesList(): Promise<ItemRef[]>;
  favoritesReorder(order: ItemRef[]): Promise<ItemRef[]>;
  recentsList(): Promise<ItemRef[]>;
  collectionOpened(item: ItemRef): Promise<null>;
  /** Liste des collections en YAML. */
  collectionsExport(): Promise<string>;
  collectionsImport(
    yaml: string,
    onProgress: (progress: CloneProgress) => void,
  ): Promise<ImportReport>;
  /** État de l'interface enregistré sous `key` (base globale). */
  uiStateGet(key: string): Promise<string | null>;
  uiStateSet(key: string, value: string): Promise<null>;
  /** Dialogue natif de choix de dossier ; `null` si annulé. */
  pickFolder(): Promise<string | null>;
  /** Dialogue natif de choix de fichier ; `extensions` vide : tous. */
  pickFile(extensions: string[]): Promise<string | null>;
  /** Vérifie un chemin écrit à la main ; `collectionId` : base des chemins relatifs. */
  pathCheck(path: string, collectionId: string | null, folder: boolean): Promise<PathCheck>;
  folderCreate(path: string): Promise<null>;
  /** Montre un dossier dans l'explorateur du système. */
  folderOpen(path: string): Promise<null>;
  /** Copie un fichier dans la collection et rend son chemin relatif. */
  fileAdopt(collectionId: string, path: string): Promise<string>;
  /** Même chose pour un fichier déposé, dont seul le contenu (base64) est connu. */
  fileAdoptContent(collectionId: string, name: string, content: string): Promise<string>;
  /** Enregistre `text` dans un fichier choisi par l'utilisateur ; `false` si annulé. */
  saveText(name: string, text: string): Promise<boolean>;

  // Import / export (plans 22 et 35). L'aperçu est gardé par le cœur jusqu'à `importApply`.
  /** Choisit un fichier à importer ; aperçu, ou `null` si annulé. */
  importPickFile(): Promise<ImportSummary | null>;
  /** Aperçu d'un texte collé (cURL, JSON, YAML, SDL). */
  importText(name: string, text: string): Promise<ImportSummary>;
  /** Télécharge `url` (action de l'utilisateur) puis en donne l'aperçu. */
  importUrl(url: string): Promise<ImportSummary>;
  /** Télécharge les schémas que l'aperçu cite sans les avoir, puis redonne l'aperçu. */
  importFetch(): Promise<ImportSummary>;
  /** Écrit l'aperçu : dans `collectionId` (dossier sous `parent`), sinon nouvelle collection. */
  importApply(collectionId: string | null, parent: string | null): Promise<ImportApplied>;
  /** Exporte la collection (ou un dossier) au format choisi ; `null` si annulé. */
  collectionExport(
    collectionId: string,
    folder: string | null,
    format: string,
  ): Promise<ExportWritten | null>;

  // Spécifications liées (plan 53). `folder` : dossier lié, `null` pour la collection.
  specList(collectionId: string): Promise<Specs>;
  specRead(collectionId: string, path: string): Promise<string>;
  specSave(collectionId: string, path: string, text: string): Promise<unknown>;
  /** Lie `spec`, ou retire le lien (`null`). */
  specLink(collectionId: string, folder: string | null, spec: string | null): Promise<unknown>;
  /** Relit le texte en cours d'édition. */
  specCheck(collectionId: string, path: string, text: string): Promise<SpecReport>;
  /** Clés permises à un endroit du document. */
  specComplete(text: string, path: string[]): Promise<SpecKey[]>;
  specSyncPreview(collectionId: string, folder: string | null): Promise<SpecChange[]>;
  specSyncApply(collectionId: string, folder: string | null, keys: string[]): Promise<SpecSynced>;
  /** Spécification réécrite d'après les requêtes, à relire avant `specSave`. */
  specUpdate(collectionId: string, folder: string | null): Promise<SpecUpdate>;

  /** Brouillon de requête d'une commande cURL collée dans la barre d'URL. */
  curlToRequest(text: string): Promise<unknown>;

  // Arbre d'une collection (plan 12). Les éléments sont désignés par leur chemin.
  /** Ouvre une collection : `onTree` reçoit l'arbre (cache, disque) puis chaque changement. */
  collectionOpen(id: string, onTree: (snapshot: TreeSnapshot) => void): Promise<null>;
  /** Crée un dossier ou une requête à la fin de `parent` (`null` : racine) ; renvoie son chemin. */
  itemCreate(
    collectionId: string,
    kind: EntryKind,
    parent: string | null,
    name: string,
  ): Promise<string>;
  itemRename(collectionId: string, path: string, name: string): Promise<string>;
  itemDuplicate(collectionId: string, path: string, name: string): Promise<string>;
  itemDelete(collectionId: string, path: string): Promise<null>;
  /** Place l'élément à `position` parmi les enfants de `parent` ; renvoie son chemin. */
  itemMove(
    collectionId: string,
    path: string,
    parent: string | null,
    position: number,
  ): Promise<string>;
  /** Cherche dans une collection (`collectionId`) ou toutes ; renvoie le nombre d'occurrences. */
  search(
    query: string,
    collectionId: string | null,
    onHit: (hit: SearchHit) => void,
  ): Promise<number>;
  searchCancel(): Promise<void>;
  /** Prépare un remplacement query → replacement (aperçu par fichier, sans écrire). */
  searchReplacePlan(
    query: string,
    replacement: string,
    regex: boolean,
    collectionId: string | null,
  ): Promise<ReplacePreview>;
  /** Applique les fichiers sélectionnés (indices de l'aperçu) ; refuse un aperçu périmé. */
  searchReplaceApply(id: number, selected: number[]): Promise<ReplaceApplied>;
  /** Annule le dernier remplacement appliqué en réécrivant le contenu d'origine gardé en mémoire. */
  searchReplaceUndo(): Promise<ReplaceApplied>;

  // Requêtes et envoi HTTP (plan 13).
  /** Contenu d'un fichier de requête (`.req.yaml`, `.soap.yaml`), en JSON. */
  requestRead(collectionId: string, path: string): Promise<JsonValue>;
  /** Description en markdown d'un dossier (`null` : la collection). */
  /** Adresse résolue, héritage et remarques d'un brouillon de requête. */
  itemContext(collectionId: string, path: string, request: JsonValue): Promise<ItemContext>;
  /** Fichiers qui citent un élément. */
  itemUsages(collectionId: string, path: string): Promise<Usage[]>;
  notesList(collectionId: string): Promise<NoteView[]>;
  /** Écrit une note, une réponse ou une modification ; rend l'identifiant. */
  noteSave(collectionId: string, note: NoteEdit): Promise<string>;
  /** Supprime une note et ses réponses. */
  noteDelete(collectionId: string, id: string): Promise<null>;
  /** Auteurs du dépôt, les plus actifs d'abord. */
  gitPeople(collectionId: string): Promise<string[]>;
  folderDocs(collectionId: string, path: string | null): Promise<string>;
  folderDocsSave(collectionId: string, path: string | null, docs: string): Promise<null>;
  /** Enregistre le brouillon en forme canonique ; le cœur diffuse l'arbre. */
  requestSave(collectionId: string, path: string, request: JsonValue): Promise<null>;
  /** En-têtes ajoutés par l'envoi (affichés grisés dans l'éditeur). */
  requestImplicitHeaders(
    collectionId: string,
    path: string,
    request: JsonValue,
  ): Promise<ImplicitHeader[]>;
  /** Ce que la requête demande et que la version web réduite ne sait pas faire. */
  requestDesktopOnly(collectionId: string, path: string, request: JsonValue): Promise<DesktopOnly>;
  /** Le brouillon vérifie le certificat du serveur (réglage hérité compris). */
  requestVerifiesTls(collectionId: string, path: string, request: JsonValue): Promise<boolean>;
  /**
   * Envoie le brouillon ; rend l'identifiant d'envoi aussitôt, les événements
   * arrivent par `onEvent`, les bilans des scripts (pre-request, post-response,
   * scripts bloqués) par `onScripts`.
   */
  requestSend(
    collectionId: string,
    path: string,
    request: JsonValue,
    /** La réponse ira dans un fichier : l'événement `large` arrive dans tous les cas. */
    save: boolean,
    onEvent: (event: ExecEvent) => void,
    onScripts?: (report: ScriptReport) => void,
  ): Promise<number>;
  /** Reçoit en mémoire le gros fichier annoncé par l'événement `large` (plan 82). */
  requestAccept(execId: number): Promise<void>;
  /** L'écrit dans un fichier choisi ; rend son emplacement, `null` si rien n'est choisi. */
  requestReceive(execId: number, name: string): Promise<string | null>;
  /** Demande la suite d'une réponse interrompue ; rend l'`ExecId` du nouvel envoi. */
  requestContinue(
    execId: number,
    save: boolean,
    onEvent: (event: ExecEvent) => void,
    onScripts: (report: ScriptReport) => void,
  ): Promise<number>;
  /**
   * Ouvre une session temps réel (WebSocket, SSE, Socket.IO) et rend son identifiant ;
   * états, messages et bilans de scripts arrivent par `onUpdate` (plan 41).
   */
  realtimeOpen(
    collectionId: string,
    path: string,
    request: JsonValue,
    /** Session archivée dont les envois sont rejoués à l'ouverture. */
    replay: number | null,
    onUpdate: (update: LiveUpdate) => void,
  ): Promise<number>;
  /** Envoie `{ kind: "message" | "emit" | "ping", value }` ; rend son numéro. */
  realtimeSend(session: number, message: JsonValue): Promise<number>;
  realtimeClose(session: number, code: number, reason: string): Promise<void>;
  /** Sessions archivées d'une requête, de la plus récente à la plus ancienne. */
  realtimeArchive(collectionId: string, itemId: string): Promise<ArchivedSession[]>;
  realtimeEvents(
    collectionId: string,
    id: number,
    after: number,
    limit: number,
  ): Promise<RealtimeEvent[]>;
  /** Aligne les messages de deux sessions archivées. */
  realtimeCompare(collectionId: string, left: number, right: number): Promise<SequenceRow[]>;
  /** Enregistre une session archivée dans un fichier choisi ; faux si annulé. */
  realtimeExport(collectionId: string, id: number, format: string): Promise<boolean>;
  /** Interrompt un envoi. */
  requestCancel(execId: number): Promise<void>;
  /** Vérifie la syntaxe d'un script sans l'exécuter (plan 26). */
  scriptLint(code: string, dialect: string): Promise<ScriptDiagnostic[]>;
  /** Traduit un script d'un dialecte à l'autre (plan 35). */
  scriptConvert(code: string, from: string, to: string): Promise<ScriptConverted>;
  /** Code JavaScript d'une assertion générée sur une valeur JSON (plan 27). */
  assertionGenerate(path: string, kind: string, value: JsonValue): Promise<string>;
  /** Fige la réponse `execId` en snapshot commité de la requête `path` (plan 27). */
  snapshotSave(
    collectionId: string,
    path: string,
    name: string,
    execId: number,
    meta: JsonValue,
    ignore: string[],
  ): Promise<string>;
  /** Code généré pour la requête résolue (plan 23). */
  codegen(
    collectionId: string,
    path: string,
    request: JsonValue,
    generator: string,
    options?: CodegenOptions,
  ): Promise<string>;
  /** Générateurs de code disponibles pour ce fichier, dans l'ordre du registre (plan 23). */
  codegenGenerators(collectionId: string, path: string): Promise<CodegenGenerator[]>;
  /** Premiers résultats d’un filtre JSONPath sur le body d'une réponse (plan 17). */
  responseJsonpath(execId: number, expression: string): Promise<Matches>;
  /** Lit une réponse hors des commandes, par `bodyPath` ou `linesPath`. */
  readBody(path: string, signal?: AbortSignal): Promise<Response>;
  /** Adresse de `frame.html`, que l'hôte sert avec sa propre politique (`ScriptFrame`). */
  frame: string;
  /** Prépare la vue par lignes d'un gros body (lue ensuite par `linesPath`). */
  responseLines(execId: number, format: BodyFormat | null): Promise<LinesInfo>;
  /** Body mis en forme, en entier. */
  responseFormatted(execId: number, format: BodyFormat): Promise<string>;
  /**
   * Page reçue, complétée de ses images, styles et polices (plan 79). Sans `asked`,
   * `null` si ce site n'est pas de ceux à toujours charger.
   */
  responsePage(
    collectionId: string,
    path: string,
    request: JsonValue,
    execId: number,
    url: string,
    contentType: string,
    asked: boolean,
  ): Promise<PagePreview | null>;
  /** Enregistre le body dans un fichier choisi par l'utilisateur ; faux si annulé. */
  responseSave(execId: number, name: string, format: BodyFormat | null): Promise<boolean>;
  /** SDL du schéma d'une requête GraphQL : fichier `schema:` ou introspection (plan 20). */
  graphqlSchema(collectionId: string, path: string, request: JsonValue): Promise<string>;
  /** Diagnostics de la requête et des variables (rendues), contre `schema` s'il est donné. */
  graphqlValidate(
    collectionId: string,
    path: string,
    request: JsonValue,
    schema: string | null,
  ): Promise<GraphqlDiagnostic[]>;
  /** Champs sélectionnés par le texte ; `null` s'il est invalide ou vide. */
  graphqlSelection(query: string, operation: string | null): Promise<GraphqlSelection | null>;
  /** Texte de la requête après une case cochée dans le constructeur visuel. */
  graphqlEdit(
    schema: string,
    query: string,
    operation: string | null,
    edit: GraphqlEdit,
  ): Promise<string>;
  /** Enregistre un SDL dans `specs/` ; renvoie son chemin. */
  graphqlSaveSchema(collectionId: string, name: string, sdl: string): Promise<string>;
  /** `data`/`errors` d'une réponse GraphQL, ou `null`. */
  responseGraphql(execId: number): Promise<GraphqlParts | null>;
  /** Services, ports et opérations d'un WSDL de la collection (plan 46). */
  soapDescribe(collectionId: string, wsdl: string): Promise<SoapDescription>;
  /** Enveloppe d'exemple de l'opération choisie. */
  soapGenerate(
    collectionId: string,
    path: string,
    request: JsonValue,
    optional: boolean,
  ): Promise<string>;
  /** Écarts entre l'enveloppe et le schéma ; ils n'empêchent pas l'envoi. */
  soapValidate(collectionId: string, path: string, request: JsonValue): Promise<SoapDiagnostic[]>;
  /** Éléments, attributs et valeurs à proposer dans l'enveloppe. */
  soapHints(collectionId: string, path: string, request: JsonValue): Promise<SoapHint[]>;
  /** Services d'un appel gRPC (plan 47) ; `reflect` interroge le serveur, sinon `null` si inconnus. */
  grpcDescribe(
    collectionId: string,
    path: string,
    request: JsonValue,
    reflect: boolean,
  ): Promise<GrpcService[] | null>;
  /** Exemple et schéma JSON du message de la méthode choisie. */
  grpcMessage(collectionId: string, path: string, request: JsonValue): Promise<GrpcMessage | null>;
  /** Enregistre le schéma donné par le serveur dans `protos/` ; renvoie son chemin. */
  grpcSaveSchema(collectionId: string, path: string, request: JsonValue): Promise<string>;
  /** Réindente un document XML sans toucher à ses balises. */
  xmlFormat(text: string): Promise<string>;
  /** Fault, arbre et JSON d'une réponse XML, ou `null`. */
  responseXml(execId: number): Promise<XmlResponse | null>;
  /** Octets, trames, connexion et certificats d'un envoi ; `null` s'ils ne sont plus gardés. */
  responseInspection(execId: number): Promise<Inspection | null>;
  /** Page du tableau JSON d'une réponse ; `path` nul = racine. */
  /** Schéma JSON déduit de la réponse, pour `expect.schema` (plan 54). */
  responseSchema(execId: number): Promise<JsonValue>;
  responseTable(
    execId: number,
    path: string | null,
    offset: number,
    limit: number,
  ): Promise<TablePage>;
  /** Recherche paginée dans l'historique de la collection (plan 18). */
  /** Jeton OAuth 2 enregistré pour ce brouillon (ou l'auth dont il hérite). */
  oauthTokenStatus(
    collectionId: string,
    path: string,
    request: JsonValue,
  ): Promise<OAuthTokenInfo | null>;
  /** Obtient un jeton ; `page` : textes affichés dans le navigateur au retour. */
  oauthTokenObtain(
    collectionId: string,
    path: string,
    request: JsonValue,
    page: { done: string; failed: string },
    onProgress: (step: OAuthProgress) => void,
  ): Promise<OAuthTokenInfo>;
  oauthTokenCancel(): Promise<void>;
  /** Révoque le jeton auprès du serveur, puis l'oublie. */
  oauthTokenRevoke(collectionId: string, key: string): Promise<null>;
  oauthTokensList(collectionId: string): Promise<OAuthTokenInfo[]>;
  /** Oublie un jeton enregistré, sans prévenir le serveur. */
  oauthTokenDelete(collectionId: string, key: string): Promise<boolean>;
  historyQuery(collectionId: string, query: HistoryQuery): Promise<HistoryRow[]>;
  historyGet(collectionId: string, id: number): Promise<HistoryDetail | null>;
  historyClear(collectionId: string): Promise<number | null>;
  historyReplay(
    collectionId: string,
    id: number,
    mode: "exact" | "currentEnvironment",
    onEvent: (event: ExecEvent) => void,
  ): Promise<number>;
  /** Enregistre une entrée comme requête de la collection ; renvoie son chemin. */
  historySave(
    collectionId: string,
    id: number,
    parent: string | null,
    name: string,
  ): Promise<string>;
  historyDiff(collectionId: string, a: number, b: number): Promise<string>;

  // Comparaison de réponses et matrice d'environnements (plan 39).
  /** Diff sémantique de deux réponses ; chaque différence arrive par `onChange`. */
  responseDiff(
    collectionId: string,
    a: ResponseRef,
    b: ResponseRef,
    ignores: string[],
    byId: boolean,
    onChange: (change: Change) => void,
  ): Promise<DiffSummary>;
  /** Chemins ignorés mémorisés pour une requête (base locale de la collection). */
  responseDiffIgnores(collectionId: string, itemId: string): Promise<string[]>;
  responseDiffIgnoreAdd(collectionId: string, itemId: string, path: string): Promise<string[]>;
  responseDiffIgnoreRemove(collectionId: string, itemId: string, path: string): Promise<string[]>;
  responseDiffIgnoresSet(collectionId: string, itemId: string, paths: string[]): Promise<string[]>;
  /** Envoie la requête sur chaque environnement en même temps ; rend les `ExecId`. */
  matrixSend(
    collectionId: string,
    requestId: string,
    envIds: string[],
    onEvent: (event: MatrixEvent) => void,
  ): Promise<number[]>;
  cookiesList(collectionId: string, domain: string | null): Promise<CookieView[]>;
  cookieSet(collectionId: string, cookie: CookieDraft): Promise<CookieView[]>;
  cookieDelete(
    collectionId: string,
    domain: string,
    path: string,
    name: string,
  ): Promise<CookieView[]>;
  cookiesClear(collectionId: string, domain: string | null): Promise<CookieView[]>;
  cookiesImport(collectionId: string, text: string): Promise<CookieView[]>;
  cookiesExport(collectionId: string): Promise<string>;
  gitOverview(collectionId: string): Promise<GitOverview>;
  gitStatus(collectionId: string): Promise<FileStatus[]>;
  gitLog(collectionId: string, limit: number | null): Promise<CommitRow[]>;
  /** Page de l'historique avec son graphe (plan 21). */
  gitGraph(collectionId: string, skip: number, limit: number): Promise<GraphPage>;
  gitCommitDiff(collectionId: string, id: string): Promise<ItemDiff[]>;
  gitBranches(collectionId: string): Promise<BranchRow[]>;
  gitStage(collectionId: string, paths: string[]): Promise<GitOverview>;
  gitUnstage(collectionId: string, paths: string[]): Promise<GitOverview>;
  gitDiscard(collectionId: string, paths: string[]): Promise<GitOverview>;
  gitCommit(
    collectionId: string,
    message: string,
    amend: boolean,
    signOff: boolean,
  ): Promise<GitOverview>;
  gitSwitch(collectionId: string, name: string): Promise<GitOverview>;
  gitBranchCreate(collectionId: string, name: string): Promise<GitOverview>;
  gitBranchDelete(collectionId: string, name: string, force: boolean): Promise<GitOverview>;
  gitMerge(collectionId: string, name: string, noFf: boolean): Promise<GitOverview>;
  /** `quiet` : travail de fond, qui échoue plutôt que de poser une question. */
  gitFetch(
    collectionId: string,
    remote: string | null,
    prune: boolean,
    quiet: boolean,
  ): Promise<GitOverview>;
  /** Questions de git et de SSH pendant une opération (plan 85). */
  onGitAsk(listener: (event: GitAsk) => void): Promise<void | null>;
  /** `answer` nul annule l'opération ; `keep` charge la clé dans l'agent SSH. */
  gitAskAnswer(id: string, answer: string | null, keep: boolean): Promise<void | null>;
  /** Pull, par fusion ou par rebase selon `git.pullMode`. */
  gitPull(collectionId: string, remote: string | null): Promise<GitOverview>;
  gitPush(collectionId: string, remote: string | null, setUpstream: boolean): Promise<GitOverview>;
  gitStashPush(
    collectionId: string,
    message: string | null,
    untracked: boolean,
  ): Promise<GitOverview>;
  gitStashPop(collectionId: string, index: number): Promise<GitOverview>;
  gitStashDrop(collectionId: string, index: number): Promise<GitOverview>;
  /** Changements de `from` à `to` (`null` : la copie de travail). */
  gitCompare(collectionId: string, from: string, to: string | null): Promise<ItemDiff[]>;
  gitConflicts(collectionId: string): Promise<ConflictFile[]>;
  gitResolve(collectionId: string, path: string, resolution: Resolution): Promise<null>;
  gitContinue(collectionId: string): Promise<null>;
  gitAbort(collectionId: string): Promise<null>;
  /** Vrai si `git merge` en ligne de commande passe par u-fetch dans ce dépôt. */
  gitDriverInstalled(collectionId: string): Promise<boolean>;
  gitDriverInstall(collectionId: string): Promise<null>;
  /** Scanne les secrets de la collection, ou seulement de son index git (plan 38). */
  secretScan(collectionId: string, staged: boolean): Promise<ScanReport>;
  /** Ajoute ou retire une empreinte de `ufetch.yaml > secretScan.allow`. */
  secretScanAllow(collectionId: string, fingerprint: string, allow: boolean): Promise<string[]>;
  /** Convertit une détection en variable secrète (valeur au trousseau, `{{nom}}` dans le fichier). */
  secretConvert(
    collectionId: string,
    finding: Finding,
    environment: string,
    name: string | null,
  ): Promise<Converted>;
  /** Diff d'un fichier, en blocs et lignes sélectionnables (plan 37). */
  gitFileDiff(collectionId: string, path: string, staged: boolean): Promise<FilePatch>;
  gitStageLines(collectionId: string, path: string, lines: number[]): Promise<GitOverview>;
  gitCheckout(collectionId: string, commit: string): Promise<GitOverview>;
  gitBranchAt(collectionId: string, name: string, commit: string): Promise<GitOverview>;
  gitCherryPick(collectionId: string, commit: string): Promise<GitOverview>;
  gitRevert(collectionId: string, commit: string): Promise<GitOverview>;
  gitReset(collectionId: string, commit: string, mode: ResetMode): Promise<GitOverview>;
  gitResetPreview(collectionId: string, commit: string): Promise<RestorePreview>;
  gitReflog(collectionId: string, limit: number): Promise<ReflogEntry[]>;
  gitUndoPreview(collectionId: string): Promise<RestorePreview>;
  gitUndo(collectionId: string): Promise<GitOverview>;
  gitReflogPreview(collectionId: string, commit: string): Promise<RestorePreview>;
  gitReflogRestore(collectionId: string, commit: string): Promise<GitOverview>;
  gitTags(collectionId: string): Promise<TagRow[]>;
  gitTagCreate(
    collectionId: string,
    name: string,
    message: string | null,
    commit: string | null,
  ): Promise<GitOverview>;
  gitTagDelete(collectionId: string, name: string): Promise<GitOverview>;
  gitTagPush(collectionId: string, remote: string | null, name: string): Promise<GitOverview>;
  gitTagDeleteRemote(collectionId: string, remote: string, name: string): Promise<GitOverview>;
  gitBranchRename(collectionId: string, old: string, newName: string): Promise<GitOverview>;
  /** Commits d'une branche absents de HEAD (perdus en la supprimant de force). */
  gitBranchUnmerged(collectionId: string, name: string): Promise<number>;
  gitBranchDeleteRemote(collectionId: string, remote: string, name: string): Promise<GitOverview>;
  gitSetUpstream(
    collectionId: string,
    branch: string,
    upstream: string | null,
  ): Promise<GitOverview>;
  gitRebase(collectionId: string, onto: string): Promise<GitOverview>;
  /** Plan d'un rebase interactif : commits de `base..HEAD`, du plus ancien au plus récent. */
  gitRebasePlan(collectionId: string, base: string): Promise<TodoItem[]>;
  /** Aperçu du résultat d'un rebase interactif, sans l'exécuter. */
  gitRebasePreview(collectionId: string, base: string, todo: TodoItem[]): Promise<RebasePreview>;
  /** Exécute un rebase interactif ; les conflits se règlent dans l'onglet Conflits. */
  gitRebaseInteractive(collectionId: string, base: string, todo: TodoItem[]): Promise<GitOverview>;
  gitRemoteBranches(collectionId: string): Promise<string[]>;
  gitRemotes(collectionId: string): Promise<RemoteRow[]>;
  gitRemoteAdd(collectionId: string, name: string, url: string): Promise<GitOverview>;
  gitRemoteSet(collectionId: string, name: string, url: string): Promise<GitOverview>;
  gitRemoteRemove(collectionId: string, name: string): Promise<GitOverview>;
  /** Seul push forcé : force-with-lease (jamais de force simple). */
  gitPushForceWithLease(collectionId: string, remote: string | null): Promise<GitOverview>;
  gitStashList(collectionId: string): Promise<StashRow[]>;
  gitStashShow(collectionId: string, index: number): Promise<string>;
  gitStashApply(collectionId: string, index: number): Promise<GitOverview>;
  gitReadIgnore(collectionId: string): Promise<string>;
  gitWriteIgnore(collectionId: string, text: string): Promise<GitOverview>;
  /** Git LFS et sous-modules détectés (signalés, non gérés). */
  gitExtras(collectionId: string): Promise<RepoExtras>;
  gitCommitUrl(collectionId: string, commit: string): Promise<string | null>;
  gitBranchUrl(collectionId: string, branch: string): Promise<string | null>;
  /** Ouvre une URL http(s) de la forge dans le navigateur du système. */
  openExternal(url: string): Promise<null>;
  /** Commits qui ont changé un élément, renommages et déplacements compris. */
  itemHistory(collectionId: string, path: string, limit: number): Promise<FileVersion[]>;
  itemCompare(
    collectionId: string,
    path: string,
    from: string,
    to: string | null,
  ): Promise<ItemComparison>;
  itemRestore(collectionId: string, path: string, commit: string): Promise<null>;
  /** Historique d'un champ d'un élément, la modification la plus récente en tête. */
  fieldBlame(collectionId: string, itemId: string, path: string): Promise<FieldVersion[]>;

  // Variables, environnements et diagnostics (plan 14).
  /** Auth effective et sa provenance (héritage `inherit` résolu). */
  requestAuth(collectionId: string, path: string, request: JsonValue): Promise<EffectiveAuth>;
  /** Aperçu d'un gabarit `{{nom}}` : texte rendu et provenance de chaque variable. */
  resolvePreview(collectionId: string, path: string, template: string): Promise<TemplatePreview>;
  environmentsList(collectionId: string): Promise<EnvironmentsState>;
  environmentActivate(collectionId: string, id: string | null): Promise<EnvironmentsState>;
  environmentSave(
    collectionId: string,
    environment: JsonValue,
    path: string | null,
  ): Promise<EnvironmentsState>;
  environmentDelete(collectionId: string, path: string): Promise<EnvironmentsState>;
  variableSetCurrent(
    collectionId: string,
    scope: string,
    environmentId: string | null,
    name: string,
    value: string | null,
  ): Promise<EnvironmentsState>;
  globalSet(name: string, value: string, secret: boolean): Promise<GlobalVariable[]>;
  globalDelete(name: string): Promise<GlobalVariable[]>;
  /** Variables non définies, URL en dur, secrets en clair… */
  collectionLint(collectionId: string): Promise<Diagnostic[]>;

  // Collection Runner (plan 30).
  /**
   * Lance une exécution ; rend son `runId` aussitôt, les événements arrivent
   * par `onEvent` et le rapport par `runReport` une fois l'exécution finie.
   */
  runStart(
    collectionId: string,
    request: RunRequest,
    onEvent: (event: RunEvent) => void,
  ): Promise<string>;
  /** Demande l'arrêt : l'exécution s'arrête avant la requête suivante. */
  runCancel(runId: string): Promise<void>;
  /** Rapport d'une exécution terminée (`cli`, `json`, `junit`, `html`). */
  runReport(runId: string, format: "cli" | "json" | "junit" | "html"): Promise<string>;
  /** Choisit un fichier de données (CSV ou JSON) et le lit. */
  runPickData(): Promise<RunData | null>;

  // Tests de charge (plan 62).
  /** Tests enregistrés, et rapports gardés du plus récent au plus ancien. */
  loadState(collectionId: string): Promise<LoadState>;
  /** Enregistre dans `path`, ou dans un nouveau fichier ; rend le chemin. */
  loadSave(collectionId: string, path: string | null, draft: JsonValue): Promise<string>;
  loadDelete(collectionId: string, path: string): Promise<void>;
  /** Rend l'identifiant du test aussitôt ; `runCancel` l'arrête. */
  loadStart(
    collectionId: string,
    draft: JsonValue,
    label: string | null,
    onEvent: (event: LoadEvent) => void,
  ): Promise<string>;
  /** Écarts entre deux rapports gardés ; `tolerance` : 0,1 pour 10 %. */
  loadCompare(
    collectionId: string,
    before: string,
    after: string,
    tolerance: number,
  ): Promise<LoadComparison>;
  loadExport(collectionId: string, reportId: string, format: "html" | "json"): Promise<string>;
  /** Script k6 d'un brouillon. */
  loadK6(collectionId: string, draft: JsonValue): Promise<string>;

  // Mode watch (plan 40).
  /** Démarre la surveillance ; rend son identifiant, les événements arrivent par `onEvent`. */
  watchStart(
    collectionId: string,
    run: WatchRun,
    onEvent: (event: WatchEvent) => void,
  ): Promise<string>;
  /** Arrête la surveillance : exécution en cours annulée, watchers fermés. */
  watchStop(watchId: string): Promise<void>;
  /** Dernières exécutions watch d'une cible, de la plus récente à la plus ancienne. */
  watchHistory(
    collectionId: string,
    target: WatchTarget,
    limit?: number | null,
  ): Promise<WatchRecord[]>;

  // Automatisations (plan 31).
  automationRead(collectionId: string, path: string): Promise<JsonValue>;
  automationSave(collectionId: string, path: string, draft: JsonValue): Promise<null>;
  /** Rejette avec la première erreur du brouillon. */
  automationCheck(draft: JsonValue): Promise<null>;
  /** Exécute le brouillon et rend son rapport à la fin. */
  automationRun(
    collectionId: string,
    draft: JsonValue,
    start: AutomationStart,
    onEvent: (event: AutoEvent) => void,
  ): Promise<AutomationReport>;
  automationControl(
    collectionId: string,
    automationId: string,
    action: AutomationAction,
  ): Promise<void>;
  /** Dernières exécutions, de la plus récente à la plus ancienne. */
  automationRuns(collectionId: string, automationId: string): Promise<AutomationReport[]>;
  /** Pagination interrompue à reprendre. */
  automationResumable(collectionId: string, automationId: string): Promise<Resumable | null>;
  /** Vrai si un fichier de sortie de la collection n'est pas ignoré par git. */
  outputTracked(collectionId: string, file: string): Promise<boolean>;
  /** Ajoute le dossier d'un fichier de sortie à `.gitignore`. */
  outputIgnore(collectionId: string, file: string): Promise<null>;
  /** Dernière réponse d'une étape, secrets masqués. */
  automationResponse(
    collectionId: string,
    automationId: string,
    step: string,
  ): Promise<StepResponse | null>;

  // Secrets personnels (plan 15) : le trousseau ne renvoie jamais la valeur en clair.
  secretSet(collectionId: string, envId: string, name: string, value: string): Promise<null>;
  secretDelete(collectionId: string, envId: string, name: string): Promise<null>;
  secretStatus(collectionId: string, envId: string, name: string): Promise<boolean>;

  // Secrets d'équipe `age` (plan 15, lot P2).
  teamState(collectionId: string): Promise<TeamState>;
  teamRecipientAdd(collectionId: string, name: string, publicKey: string): Promise<TeamState>;
  teamRecipientRemove(collectionId: string, nameOrKey: string): Promise<TeamState>;
  teamSecretSet(
    collectionId: string,
    environmentPath: string,
    name: string,
    value: string | null,
  ): Promise<TeamState>;
}
