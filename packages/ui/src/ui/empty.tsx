import type { ReactNode } from "react";
import { Illustration, type IllustrationName } from "../illustrations";

/** État vide centré : illustration, message, action éventuelle. */
export function Empty({
  illustration,
  text,
  children,
}: {
  illustration: IllustrationName;
  text: string;
  children?: ReactNode;
}) {
  return (
    <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 overflow-auto p-6 text-center">
      <Illustration name={illustration} />
      <p className="max-w-sm text-fg-muted">{text}</p>
      {children}
    </div>
  );
}
