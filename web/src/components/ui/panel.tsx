import type { ComponentProps, ReactNode } from "react";

import { cn } from "../../lib/cn";
import {
  Card as ShadcnCard,
  CardAction,
  CardDescription,
  CardHeader as ShadcnCardHeader,
} from "./card";

/**
 * KRIDA's panel wrapper around the shadcn/ui Card primitive.
 *
 * The shell keeps one consistent surface (`.panel`) while the semantic
 * header pieces come from shadcn/ui.
 */
export function Card({ className, ...props }: ComponentProps<"section">) {
  return (
    <ShadcnCard
      className={cn("panel gap-0 rounded-xl py-0 ring-0 [--card-spacing:0px]", className)}
      {...(props as ComponentProps<"div">)}
    />
  );
}

/** The header strip of a card, with a title and optional trailing content. */
export function CardHeader({
  title,
  description,
  actions,
  className,
}: {
  title: string;
  description?: string;
  actions?: ReactNode;
  className?: string;
}) {
  return (
    <ShadcnCardHeader
      className={cn(
        "flex flex-wrap items-start justify-between gap-3 rounded-t-xl border-b border-border px-5 py-4",
        className,
      )}
    >
      <div className="min-w-0">
        <h2 className="type-title text-balance text-[16px] leading-5 text-text">{title}</h2>
        {description !== undefined && (
          <CardDescription className="mt-1 max-w-2xl text-[12.5px] leading-relaxed text-muted">
            {description}
          </CardDescription>
        )}
      </div>
      {actions !== undefined && (
        <CardAction className="static col-auto row-auto self-auto justify-self-auto">
          <div className="flex shrink-0 items-center gap-2">{actions}</div>
        </CardAction>
      )}
    </ShadcnCardHeader>
  );
}
