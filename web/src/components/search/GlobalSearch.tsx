import {
  Activity,
  ArrowRight,
  LayoutDashboard,
  Monitor,
  Package,
  ScrollText,
  Search,
  ShieldAlert,
  SlidersHorizontal,
  Timer,
  Users,
} from "lucide-react";
import { useEffect, useId, useMemo, useRef, useState } from "react";
import type { KeyboardEvent } from "react";
import { useNavigate } from "react-router";
import { useQuery } from "@tanstack/react-query";
import { Dialog as DialogPrimitive } from "radix-ui";

import { useAuth } from "../../app/auth";
import { queryKeys } from "../../app/query";
import { GlassSearch, type GlassSearchLayer } from "../liquid-glass/glass-search";
import { api } from "../../lib/api/client";
import type { Permission } from "../../lib/api/schemas";
import { cn } from "../../lib/cn";

interface PageEntry {
  value: string;
  label: string;
  description: string;
  icon: typeof LayoutDashboard;
  permissions: readonly Permission[];
}

const PAGES: readonly PageEntry[] = [
  {
    value: "/",
    label: "Overview",
    description: "Venue status, floor grid and open alerts",
    icon: LayoutDashboard,
    permissions: ["view_fleet"],
  },
  {
    value: "/alerts",
    label: "Alerts",
    description: "Alert queue and history",
    icon: ShieldAlert,
    permissions: ["view_fleet"],
  },
  {
    value: "/sessions",
    label: "Sessions",
    description: "Customer rentals at the desk",
    icon: Timer,
    permissions: ["view_fleet"],
  },
  {
    value: "/pcs",
    label: "Fleet",
    description: "Gaming PCs and agent status",
    icon: Monitor,
    permissions: ["view_fleet"],
  },
  {
    value: "/inventory",
    label: "Inventory",
    description: "Registered peripherals and where they are",
    icon: Package,
    permissions: ["view_fleet"],
  },
  {
    value: "/events",
    label: "Events",
    description: "Raw agent reports kept as evidence",
    icon: Activity,
    permissions: ["view_fleet"],
  },
  {
    value: "/audit",
    label: "Audit",
    description: "Who changed what, and when",
    icon: ScrollText,
    permissions: ["view_audit"],
  },
  {
    value: "/settings",
    label: "Settings",
    description: "Disconnection policy and alert rules",
    icon: SlidersHorizontal,
    permissions: ["view_fleet"],
  },
  {
    value: "/administration",
    label: "Administration",
    description: "Operator accounts and enrolment tokens",
    icon: Users,
    permissions: ["manage_users", "manage_devices"],
  },
];

interface CommandResult {
  key: string;
  kind: "page" | "pc";
  label: string;
  description: string;
  to: string;
  icon: typeof LayoutDashboard;
}

/**
 * The global command palette: permitted pages plus real gaming PCs searched
 * through the server. Opens from the top bar or Ctrl/⌘ + K, navigates with the
 * arrow keys and Enter, and restores focus to its trigger on close.
 */
export function GlobalSearch() {
  const navigate = useNavigate();
  const { can } = useAuth();
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const listId = useId();

  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        if (open) {
          setOpen(false);
          setQuery("");
        } else {
          setQuery("");
          setActive(0);
          setOpen(true);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  const pages = useMemo<CommandResult[]>(
    () =>
      PAGES.filter((page) => page.permissions.some((permission) => can(permission))).map(
        (page) => ({
          key: `page:${page.value}`,
          kind: "page",
          label: page.label,
          description: page.description,
          to: page.value,
          icon: page.icon,
        }),
      ),
    [can],
  );

  const glassLayers = useMemo<GlassSearchLayer[]>(
    () => [
      {
        value: "pages",
        label: "Pages",
        icon: <Search aria-hidden="true" />,
        items: pages.map((page) => {
          const Icon = page.icon;
          return {
            value: page.to,
            label: page.label,
            description: page.description,
            icon: <Icon aria-hidden="true" />,
            keywords: [page.description],
          };
        }),
      },
      {
        value: "pcs",
        label: "Gaming PCs",
        icon: <Monitor aria-hidden="true" />,
        search: async (nextQuery, signal) => {
          const nextTerm = nextQuery.trim();
          if (nextTerm === "") return [];
          try {
            const result = await api.pcs({ q: nextTerm, limit: 8, status: "all" });
            if (signal.aborted) return [];
            return result.pcs.map((pc) => ({
              value: pc.id,
              label: pc.name,
              description: `${pc.status === "online" ? "Online" : "Offline"}${
                pc.location === null || pc.location === undefined ? "" : ` · ${pc.location}`
              }`,
              icon: <Monitor aria-hidden="true" />,
              keywords: [pc.location ?? "", pc.status],
            }));
          } catch {
            return [];
          }
        },
      },
    ],
    [pages],
  );

  const term = query.trim().toLowerCase();
  const pageResults = term === ""
    ? pages
    : pages.filter(
        (page) =>
          page.label.toLowerCase().includes(term) ||
          page.description.toLowerCase().includes(term),
      );

  const canViewFleet = can("view_fleet");
  const pcQuery = useQuery({
    queryKey: queryKeys.pcs({ q: query.trim(), limit: 8, status: "all" }),
    queryFn: () => api.pcs({ q: query.trim(), limit: 8, status: "all" }),
    enabled: open && term !== "" && canViewFleet,
    staleTime: 15_000,
  });

  const pcResults = useMemo<CommandResult[]>(
    () =>
      term === ""
        ? []
        : (pcQuery.data?.pcs ?? []).map((pc) => ({
            key: `pc:${pc.id}`,
            kind: "pc" as const,
            label: pc.name,
            description: `${pc.status === "online" ? "Online" : "Offline"}${
              pc.location === null || pc.location === undefined ? "" : ` · ${pc.location}`
            } · ${pc.devices_present} ${pc.devices_present === 1 ? "device" : "devices"}`,
            to: `/pcs/${pc.id}`,
            icon: Monitor,
          })),
    [pcQuery.data, term],
  );

  const results = useMemo(() => [...pageResults, ...pcResults], [pageResults, pcResults]);
  const activeIndex = results.length === 0 ? -1 : Math.min(active, results.length - 1);

  const close = () => {
    setOpen(false);
    setQuery("");
    setActive(0);
  };

  const go = (result: CommandResult | undefined) => {
    if (result === undefined) return;
    close();
    void navigate(result.to);
  };

  const onInputKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      if (results.length > 0) setActive((current) => (current + 1) % results.length);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      if (results.length > 0) setActive((current) => (current - 1 + results.length) % results.length);
    } else if (event.key === "Enter") {
      event.preventDefault();
      go(results[activeIndex]);
    } else if (event.key === "Escape") {
      event.preventDefault();
      close();
    }
  };

  const optionId = (index: number) => `${listId}-option-${index}`;

  return (
    <>
      <GlassSearch
        label="Quick search pages and gaming PCs"
        placeholder="Search or jump to…"
        className="krida-search hidden w-52 lg:block xl:w-64"
        layers={glassLayers}
        layersAfter={550}
        limit={7}
        empty="Nothing matches that search"
        onAction={(item, layer) => {
          if (layer.value === "pages") void navigate(item.value);
          else void navigate(`/pcs/${item.value}`);
        }}
      />
      <button
        type="button"
        onClick={() => {
          setQuery("");
          setActive(0);
          setOpen(true);
        }}
        aria-label="Search pages and gaming PCs — Search or jump to… Ctrl K"
        aria-haspopup="dialog"
        aria-keyshortcuts="Control+K Meta+K"
        className="inline-flex size-9 items-center justify-center gap-2 rounded-[5px] border border-border bg-surface p-0 text-xs text-muted transition-colors hover:border-border-strong hover:text-text focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus lg:hidden"
      >
        <Search className="size-4 shrink-0" aria-hidden="true" />
      </button>

      <DialogPrimitive.Root
        open={open}
        onOpenChange={(next) => {
          if (!next) close();
          else setOpen(true);
        }}
      >
        <DialogPrimitive.Portal>
          <DialogPrimitive.Overlay className="dialog-overlay fixed inset-0 z-[70]" />
          <DialogPrimitive.Content
            aria-describedby={`${listId}-description`}
            className="command-panel fixed left-1/2 top-[10vh] z-[80] flex max-h-[76vh] w-[min(42rem,calc(100vw-1.5rem))] -translate-x-1/2 flex-col overflow-hidden text-text outline-none"
          >
            <DialogPrimitive.Title className="sr-only">
              Search pages and gaming PCs
            </DialogPrimitive.Title>
            <DialogPrimitive.Description id={`${listId}-description`} className="sr-only">
              Type to filter pages and search gaming PCs, then use the arrow keys and Enter to open a result.
            </DialogPrimitive.Description>

            <div className="flex items-center gap-3 border-b border-border-strong px-4 py-1">
              <Search className="size-4 shrink-0 text-muted" aria-hidden="true" />
              <input
                ref={inputRef}
                autoFocus
                type="text"
                role="combobox"
                aria-expanded="true"
                aria-controls={listId}
                aria-autocomplete="list"
                aria-activedescendant={activeIndex >= 0 ? optionId(activeIndex) : undefined}
                aria-label="Search pages and gaming PCs"
                value={query}
                onChange={(event) => {
                  setQuery(event.target.value);
                  setActive(0);
                }}
                onKeyDown={onInputKeyDown}
                placeholder="Search pages and gaming PCs…"
                className="h-13 min-w-0 flex-1 bg-transparent py-4 text-[15px] text-text outline-none placeholder:text-muted"
              />
              <kbd className="hidden shrink-0 rounded-[3px] border border-border bg-surface-2 px-1.5 py-0.5 font-mono text-[9.5px] text-muted sm:inline">
                ESC
              </kbd>
            </div>

            <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain p-2">
              {results.length === 0 ? (
                <div className="px-4 py-8 text-center">
                  {term !== "" && pcQuery.isFetching ? (
                    <p role="status" className="text-sm text-muted">
                      Searching gaming PCs…
                    </p>
                  ) : (
                    <>
                      <p className="text-sm font-medium text-text">Nothing matches that search</p>
                      <p className="mt-1 text-xs text-muted">
                        Try a page name such as “Alerts”, or a PC name or location.
                      </p>
                    </>
                  )}
                </div>
              ) : (
                <div role="listbox" id={listId} aria-label="Search results" className="flex flex-col gap-0.5">
                  {results.map((result, index) => {
                    const Icon = result.icon;
                    const showHeading =
                      index === 0 || results[index - 1].kind !== result.kind;
                    return (
                      <div key={result.key} role="presentation">
                        {showHeading && (
                          <p className="flex items-center gap-2 px-2.5 pb-1 pt-2 font-mono text-[10px] font-semibold uppercase tracking-[0.14em] text-muted">
                            {result.kind === "page" ? "Pages" : "Gaming PCs"}
                            <span className="h-px flex-1 bg-border" aria-hidden="true" />
                            {result.kind === "pc" && pcQuery.isFetching && (
                              <span className="normal-case tracking-normal">searching…</span>
                            )}
                          </p>
                        )}
                        <button
                          id={optionId(index)}
                          type="button"
                          role="option"
                          aria-selected={index === activeIndex}
                          data-active={index === activeIndex ? "true" : "false"}
                          tabIndex={-1}
                          onMouseEnter={() => setActive(index)}
                          onClick={() => go(result)}
                          className="command-row focus-visible:outline-none"
                        >
                          <span className="grid size-8 shrink-0 place-items-center rounded-[4px] border border-border bg-surface text-muted">
                            <Icon className="size-4" aria-hidden="true" />
                          </span>
                          <span className="min-w-0 flex-1">
                            <span className="block truncate text-[13px] font-semibold text-text">
                              {result.label}
                            </span>
                            <span className="mt-0.5 block truncate text-[11.5px] text-muted">
                              {result.description}
                            </span>
                          </span>
                          <ArrowRight
                            className={cn(
                              "size-4 shrink-0 text-muted transition-opacity",
                              index === activeIndex ? "opacity-100" : "opacity-0",
                            )}
                            aria-hidden="true"
                          />
                        </button>
                      </div>
                    );
                  })}
                  {term !== "" && canViewFleet && pcQuery.isError && (
                    <p className="px-2.5 py-2 text-xs text-warning" role="status">
                      PC search is unavailable right now. Page results are still shown.
                    </p>
                  )}
                  {term !== "" && !canViewFleet && (
                    <p className="px-2.5 py-2 text-xs text-muted">
                      PC search is not available for this account.
                    </p>
                  )}
                </div>
              )}
            </div>

            <div className="flex flex-wrap items-center gap-x-4 gap-y-1 border-t border-border bg-surface-2/50 px-4 py-2 font-mono text-[10px] uppercase tracking-[0.08em] text-muted">
              <span>↑↓ Move</span>
              <span>↵ Open</span>
              <span className="hidden sm:inline">Esc Close</span>
              {term !== "" && pcQuery.isFetching && (
                <span className="ml-auto normal-case tracking-normal">Searching fleet…</span>
              )}
            </div>
          </DialogPrimitive.Content>
        </DialogPrimitive.Portal>
      </DialogPrimitive.Root>
    </>
  );
}

export default GlobalSearch;
