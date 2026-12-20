import type { Component, JSX } from "solid-js";
// Seul fichier autorisé à importer Lucide (règle oxlint) ; une icône par import.
import AppWindow from "lucide-solid/icons/app-window";
import ChevronDown from "lucide-solid/icons/chevron-down";
import ChevronRight from "lucide-solid/icons/chevron-right";
import Archive from "lucide-solid/icons/archive";
import CircleAlert from "lucide-solid/icons/circle-exclamation-point";
import Command from "lucide-solid/icons/command";
import Copy from "lucide-solid/icons/copy";
import Download from "lucide-solid/icons/download";
import FileText from "lucide-solid/icons/file-text";
import Folder from "lucide-solid/icons/folder";
import FolderOpen from "lucide-solid/icons/folder-open";
import FolderPlus from "lucide-solid/icons/folder-plus";
import FolderSearch from "lucide-solid/icons/folder-search";
import GitBranch from "lucide-solid/icons/git-branch";
import GitFork from "lucide-solid/icons/git-fork";
import GripVertical from "lucide-solid/icons/grip-vertical";
import Network from "lucide-solid/icons/network";
import PanelLeft from "lucide-solid/icons/panel-left";
import Pencil from "lucide-solid/icons/pencil";
import Pin from "lucide-solid/icons/pin";
import Plus from "lucide-solid/icons/plus";
import Radio from "lucide-solid/icons/radio";
import RotateCcw from "lucide-solid/icons/rotate-ccw";
import Rows2 from "lucide-solid/icons/rows-2";
import Search from "lucide-solid/icons/search";
import Send from "lucide-solid/icons/send";
import SettingsIcon from "lucide-solid/icons/settings";
import Sparkles from "lucide-solid/icons/sparkles";
import ShieldCheck from "lucide-solid/icons/shield-check";
import Star from "lucide-solid/icons/star";
import Trash from "lucide-solid/icons/trash";
import Type from "lucide-solid/icons/type";
import Upload from "lucide-solid/icons/upload";
import X from "lucide-solid/icons/x";
import ZoomIn from "lucide-solid/icons/zoom-in";
import ZoomOut from "lucide-solid/icons/zoom-out";

type IconComponent = Component<JSX.SvgSVGAttributes<SVGSVGElement> & { size?: number | string }>;

// Icônes maison (protocoles sans équivalent Lucide) : source unique dans
// assets/protocols/*.svg, même style que Lucide (grille 24, trait 2, currentColor).
const custom = import.meta.glob<string>("../../../assets/protocols/*.svg", {
  query: "?raw",
  import: "default",
  eager: true,
});

function svgIcon(name: string): IconComponent {
  const svg = custom[`../../../assets/protocols/${name}.svg`];
  if (svg === undefined) throw new Error(`assets/protocols/${name}.svg manquant`);
  // Contenu local, figé au build : aucune donnée externe n'est injectée.
  return () => <span class="uf-svg" innerHTML={svg} />;
}

/** Protocoles connus ; chacun a une icône `protocol.<nom>` dans le registre. */
export const PROTOCOLS = [
  "http",
  "websocket",
  "sse",
  "socketio",
  "graphql",
  "grpc",
  "mqtt",
  "soap",
  "mcp",
  "llm",
] as const;

/** Registre des icônes par rôle : les écrans nomment un rôle, jamais une icône Lucide. */
export const icons = {
  "action.send": Send,
  "action.search": Search,
  "action.close": X,
  "action.new": Plus,
  "action.pin": Pin,
  "action.reopen": RotateCcw,
  "action.zoom-in": ZoomIn,
  "action.zoom-out": ZoomOut,
  "action.edit": Pencil,
  "action.delete": Trash,
  "action.favorite": Star,
  "action.drag": GripVertical,
  "action.import": Upload,
  "action.export": Download,
  "collection.open": FolderOpen,
  "collection.add": FolderOpen,
  "collection.clone": GitFork,
  "collection.relocate": FolderSearch,
  "collection.archived": Archive,
  "action.duplicate": Copy,
  "action.search-all": Search,
  "tree.folder": Folder,
  "tree.folder-open": FolderOpen,
  "tree.new-folder": FolderPlus,
  "tree.example": FileText,
  "tree.expand": ChevronRight,
  "tree.collapse": ChevronDown,
  "app.command": Command,
  "app.window": AppWindow,
  "app.sidebar": PanelLeft,
  "app.layout": Rows2,
  "app.fonts": Type,
  "app.settings": SettingsIcon,
  "tab.start": FileText,
  "protocol.http": Network,
  "protocol.websocket": Radio,
  "protocol.sse": svgIcon("sse"),
  "protocol.socketio": svgIcon("socketio"),
  "protocol.graphql": svgIcon("graphql"),
  "protocol.grpc": svgIcon("grpc"),
  "protocol.mqtt": svgIcon("mqtt"),
  "protocol.soap": svgIcon("soap"),
  "protocol.mcp": svgIcon("mcp"),
  "protocol.llm": Sparkles,
  "git.branch": GitBranch,
  "status.error": CircleAlert,
  "env.protected": ShieldCheck,
} satisfies Record<string, IconComponent>;

export type IconName = keyof typeof icons;

/**
 * Icône du registre, à la taille `--uf-icon-size` (densité). Sans `label`, elle
 * est décorative (`aria-hidden`) ; avec, `label` (déjà traduit) devient son nom
 * accessible et son infobulle.
 */
export function Icon(props: { name: IconName; label?: string; class?: string }) {
  const Svg = icons[props.name];
  return (
    <span
      class={props.class ? `uf-icon ${props.class}` : "uf-icon"}
      role={props.label ? "img" : undefined}
      aria-label={props.label}
      aria-hidden={props.label ? undefined : "true"}
      title={props.label}
    >
      <Svg width="100%" height="100%" aria-hidden="true" />
    </span>
  );
}
