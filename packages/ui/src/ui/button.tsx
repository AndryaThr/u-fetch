import { cva, type VariantProps } from "class-variance-authority";
import type { ComponentProps } from "react";
import { cn } from "./cn";

const button = cva(
  "inline-flex shrink-0 cursor-pointer items-center justify-center gap-1.5 rounded-md whitespace-nowrap transition-colors disabled:cursor-default disabled:opacity-50",
  {
    variants: {
      variant: {
        primary: "bg-primary font-semibold text-primary-foreground hover:brightness-110",
        outline: "border border-input bg-control hover:bg-bg-hover",
        ghost:
          "text-fg-muted hover:bg-bg-hover hover:text-fg aria-pressed:bg-bg-selected aria-pressed:text-fg",
        danger: "border border-danger bg-bg text-danger hover:bg-bg-hover",
      },
      size: { default: "h-control px-3", icon: "size-control" },
    },
    defaultVariants: { variant: "outline", size: "default" },
  },
);

type Variants = VariantProps<typeof button>;
interface ButtonProps extends Variants, ComponentProps<"button"> {}

export function Button({ className, variant, size, type = "button", ...props }: ButtonProps) {
  return <button type={type} className={cn(button({ variant, size }), className)} {...props} />;
}
