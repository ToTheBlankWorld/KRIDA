import type * as React from "react";
import { cn } from "cn";
import { ChevronDownIcon } from "lucide-react";

type NativeSelectProps = Omit<React.ComponentProps<"select">, "size"> & {
  size?: "sm" | "default";
};

/** shadcn/ui NativeSelect, themed with KRIDA's design tokens. */
function NativeSelect({ className, size = "default", ...props }: NativeSelectProps) {
  return (
    <div
      className={cn("group/native-select relative w-fit has-[select:disabled]:opacity-50", className)}
      data-slot="native-select-wrapper"
      data-size={size}
    >
      <select
        data-slot="native-select"
        data-size={size}
        className="field-shell w-full min-w-0 appearance-none rounded-lg border border-border pr-8 text-text shadow-[inset_0_1px_2px_rgba(0,0,0,0.08)] outline-none transition-colors hover:border-border-strong focus-visible:border-accent focus-visible:ring-2 focus-visible:ring-accent/25 disabled:cursor-not-allowed disabled:opacity-55 data-[size=default]:h-10 data-[size=default]:pl-3 data-[size=default]:text-sm data-[size=sm]:h-8 data-[size=sm]:pl-2.5 data-[size=sm]:text-xs"
        {...props}
      />
      <ChevronDownIcon
        className="pointer-events-none absolute right-2.5 top-1/2 size-3.5 -translate-y-1/2 select-none text-muted"
        aria-hidden="true"
        data-slot="native-select-icon"
      />
    </div>
  );
}

function NativeSelectOption({ className, ...props }: React.ComponentProps<"option">) {
  return <option data-slot="native-select-option" className={cn("bg-surface text-text", className)} {...props} />;
}

function NativeSelectOptGroup({ className, ...props }: React.ComponentProps<"optgroup">) {
  return <optgroup data-slot="native-select-optgroup" className={cn("bg-surface text-text", className)} {...props} />;
}

export { NativeSelect, NativeSelectOptGroup, NativeSelectOption };
