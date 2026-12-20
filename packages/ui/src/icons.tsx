import type { Component, JSX } from "solid-js";
// Seul fichier autorisé à importer Lucide (règle oxlint) ; une icône par import.
import AppWindow from "lucide-solid/icons/app-window";
import CircleAlert from "lucide-solid/icons/circle-exclamation-point";
import Command from "lucide-solid/icons/command";
import FileText from "lucide-solid/icons/file-text";
import GitBranch from "lucide-solid/icons/git-branch";
import Network from "lucide-solid/icons/network";
import PanelLeft from "lucide-solid/icons/panel-left";
import Pin from "lucide-solid/icons/pin";
import Plus from "lucide-solid/icons/plus";
import Radio from "lucide-solid/icons/radio";
import RotateCcw from "lucide-solid/icons/rotate-ccw";
import Rows2 from "lucide-solid/icons/rows-2";
import Search from "lucide-solid/icons/search";
import Send from "lucide-solid/icons/send";
import ShieldCheck from "lucide-solid/icons/shield-check";
import Type from "lucide-solid/icons/type";
import X from "lucide-solid/icons/x";
import ZoomIn from "lucide-solid/icons/zoom-in";
import ZoomOut from "lucide-solid/icons/zoom-out";

type IconComponent = Component<JSX.SvgSVGAttributes<SVGSVGElement> & { size?: number | string }>;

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
  "app.command": Command,
  "app.window": AppWindow,
  "app.sidebar": PanelLeft,
  "app.layout": Rows2,
  "app.fonts": Type,
  "tab.start": FileText,
  "protocol.http": Network,
  "protocol.websocket": Radio,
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
