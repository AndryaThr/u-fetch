import type {
  BranchRow,
  ConflictFile,
  CoreError,
  EnvironmentsState,
  FileStatus,
  GitOverview,
  GraphPage,
  ReflogEntry,
  RemoteRow,
  ScanReport,
  RepoExtras,
  RestorePreview,
  StashRow,
  TagRow,
} from "../bindings";
import { useApp } from "../context";

/** Tout ce que le dialogue Git relit après une opération. */
export interface GitSnapshot {
  overview: GitOverview;
  files: FileStatus[];
  graph: GraphPage;
  branches: BranchRow[];
  conflicts: ConflictFile[];
  driver: boolean;
  remotes: RemoteRow[];
  tags: TagRow[];
  stashes: StashRow[];
  extras: RepoExtras;
  reflog: ReflogEntry[];
  ignore: string;
  remoteBranches: string[];
  scan: ScanReport;
  environments: EnvironmentsState;
}

type Action = () => Promise<unknown>;

/** Ce que chaque onglet reçoit du dialogue. */
export interface GitPanelProps {
  collectionId: string;
  snapshot: GitSnapshot;
  busy: boolean;
  /** Lance une action puis relit tout l'état du dépôt. */
  act(action: Action): void;
  /** Lance une lecture (sans relire tout) ; les erreurs vont dans ErrorText. */
  run(action: Action): Promise<void>;
  setError(error: CoreError | undefined): void;
}

/** Aperçu d'un reset ou d'une annulation : fichiers, lignes et commits concernés. */
export function PreviewSummary({ preview }: { preview: RestorePreview }) {
  const { t } = useApp().i18n;
  const shown = preview.files.slice(0, 20);
  return (
    <>
      <span className="block">
        {t("git-reset-summary", {
          count: preview.files.length,
          additions: preview.additions,
          deletions: preview.deletions,
        })}
      </span>
      {preview.commitsRemoved > 0 && (
        <span className="block">
          {t("git-reset-commits-removed", { count: preview.commitsRemoved })}
        </span>
      )}
      {preview.commitsRestored > 0 && (
        <span className="block">
          {t("git-reset-commits-restored", { count: preview.commitsRestored })}
        </span>
      )}
      {shown.map((file) => (
        <span key={file.path} className="block font-output break-all">
          {t("git-reset-file", {
            path: file.path,
            additions: file.additions,
            deletions: file.deletions,
          })}
        </span>
      ))}
      {shown.length < preview.files.length && <span className="block">…</span>}
    </>
  );
}
