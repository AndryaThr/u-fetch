import type { ComponentType } from "react";
// Seul fichier autorisé à importer Lucide (règle oxlint).
import {
  AlignLeft,
  Bold,
  Italic,
  Strikethrough,
  Heading1,
  Heading2,
  Heading3,
  List,
  ListOrdered,
  ListChecks,
  TextQuote,
  SquareCode,
  Table2,
  Minus,
  Link,
  Code,
  Cable,
  ChevronDown,
  ChevronRight,
  ChevronsRight,
  CircleAlert,
  Info,
  Columns2,
  Command,
  Copy,
  Download,
  Ellipsis,
  Eye,
  FileCheck,
  FileText,
  Folder,
  Gauge,
  FolderOpen,
  FolderPlus,
  GitBranch,
  House,
  Layers,
  Moon,
  Network,
  PanelLeft,
  PanelRight,
  MessageSquare,
  CornerDownRight,
  Pencil,
  Pin,
  Plus,
  Repeat,
  RotateCcw,
  Rows2,
  Rows4,
  Grid3x3,
  FileDiff,
  CircleQuestionMark,
  PanelLeftOpen,
  PanelLeftClose,
  RefreshCw,
  Search,
  Send,
  Settings,
  ShieldCheck,
  ShieldOff,
  Star,
  Sun,
  Trash2,
  Type,
  X,
  Braces,
  CodeXml,
  Dices,
  GripVertical,
  Stethoscope,
  Play,
  Upload,
  Camera,
  Funnel,
  History,
  Cookie,
  KeyRound,
  Check,
  ArrowDown,
  ArrowUp,
  Pause,
  Square,
  StepForward,
  Unlink,
  Workflow,
  Puzzle,
  Radar,
  Sparkles,
  ExternalLink,
  Languages,
  Lightbulb,
  Megaphone,
  Menu,
  Monitor,
  TriangleAlert,
} from "lucide-react";
import { cn } from "./ui/cn";

type IconComponent = ComponentType<{ className?: string }>;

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
  return function CustomIcon({ className }) {
    return (
      <span
        className={cn("inline-block [&>svg]:size-full", className)}
        dangerouslySetInnerHTML={{ __html: svg }}
      />
    );
  };
}

/** Registre des icônes par rôle : les écrans nomment un rôle, jamais une icône Lucide. */
export const icons = {
  "action.send": Send,
  "action.search": Search,
  "action.close": X,
  "action.new": Plus,
  "action.list": ChevronsRight,
  "action.pin": Pin,
  "action.reopen": RotateCcw,
  "action.edit": Pencil,
  "action.move": GripVertical,
  "action.delete": Trash2,
  "action.duplicate": Copy,
  "action.favorite": Star,
  "action.export": Download,
  "action.more": Ellipsis,
  "collection.open": FolderOpen,
  "tree.folder": Folder,
  "tree.folder-open": FolderOpen,
  "tree.new-folder": FolderPlus,
  "tree.example": FileText,
  "tree.expand": ChevronRight,
  "tree.collapse": ChevronDown,
  "app.home": House,
  "app.collections": Layers,
  "app.command": Command,
  "app.sidebar": PanelLeft,
  "app.panel": PanelRight,
  "app.notes": MessageSquare,
  "action.reply": CornerDownRight,
  "app.settings": Settings,
  "app.help": CircleQuestionMark,
  "app.feedback": Megaphone,
  "rail.expand": PanelLeftOpen,
  "rail.collapse": PanelLeftClose,
  "git.fetch": RefreshCw,
  "app.density": Rows4,
  "app.fonts": Type,
  "app.theme-light": Sun,
  "app.theme-dark": Moon,
  "layout.stacked": Rows2,
  "layout.columns": Columns2,
  "protocol.http": Network,
  "protocol.graphql": svgIcon("graphql"),
  "protocol.soap": svgIcon("soap"),
  "protocol.ws": Cable,
  "protocol.sse": svgIcon("sse"),
  "protocol.sio": svgIcon("socketio"),
  "protocol.grpc": svgIcon("grpc"),
  "protocol.mqtt": svgIcon("mqtt"),
  "protocol.mcp": svgIcon("mcp"),
  "protocol.llm": Sparkles,
  "git.branch": GitBranch,
  "status.error": CircleAlert,
  "status.info": Info,
  "status.done": Check,
  "status.unverified": ShieldOff,
  "env.protected": ShieldCheck,
  "env.manage": Braces,
  "variable.dynamic": Dices,
  "action.code": CodeXml,
  "action.format": AlignLeft,
  "text.bold": Bold,
  "text.italic": Italic,
  "text.strike": Strikethrough,
  "text.code": Code,
  "text.heading1": Heading1,
  "text.heading2": Heading2,
  "text.heading3": Heading3,
  "text.bullets": List,
  "text.numbers": ListOrdered,
  "text.tasks": ListChecks,
  "text.quote": TextQuote,
  "text.code-block": SquareCode,
  "text.table": Table2,
  "text.rule": Minus,
  "text.link": Link,
  "action.check": Stethoscope,
  "action.run": Play,
  "action.watch": Eye,
  "action.import": Upload,
  "action.snapshot": Camera,
  "action.filter": Funnel,
  "app.history": History,
  "app.cookies": Cookie,
  "app.tokens": KeyRound,
  "app.specs": FileCheck,
  "app.load": Gauge,
  "app.capture": Radar,
  "app.plugins": Puzzle,
  "app.automation": Workflow,
  "action.pause": Pause,
  "action.stop": Square,
  "action.step": StepForward,
  "automation.loop": Repeat,
  "automation.group": Layers,
  "action.up": ArrowUp,
  "action.down": ArrowDown,
  "action.detach": Unlink,
  "action.compare": FileDiff,
  "action.matrix": Grid3x3,
  "action.external": ExternalLink,
  "app.language": Languages,
  "app.menu": Menu,
  "app.theme-system": Monitor,
  "status.tip": Lightbulb,
  "status.warning": TriangleAlert,
} satisfies Record<string, IconComponent>;

export type IconName = keyof typeof icons;

/**
 * Icône du registre, à la taille `--uf-icon-size` (densité). Sans `label`, elle
 * est décorative ; avec, `label` (déjà traduit) devient son nom accessible.
 */
export function Icon({
  name,
  label,
  className,
}: {
  name: IconName;
  label?: string;
  className?: string;
}) {
  const Svg = icons[name];
  return (
    <span
      className={cn("inline-flex size-icon shrink-0", className)}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : "true"}
      title={label}
    >
      <Svg className="size-full" />
    </span>
  );
}
