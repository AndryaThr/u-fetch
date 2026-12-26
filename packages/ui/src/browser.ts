/** Famille et version du navigateur, puis système : ce qu'un feedback peut joindre. */
export function browserName(agent = navigator.userAgent): string {
  const [, name = "", version = ""] =
    /(Edg|OPR|Firefox)\/(\d+)/.exec(agent) ??
    /(Chrome)\/(\d+)/.exec(agent) ??
    /(Version)\/(\d+)/.exec(agent) ??
    [];
  const [system = ""] = /Windows|Android|iPhone|iPad|Mac OS X|CrOS|Linux/.exec(agent) ?? [];
  const names: Record<string, string> = { Edg: "Edge", OPR: "Opera", Version: "Safari" };
  return `${names[name] ?? name} ${version} ${system}`.trim();
}
