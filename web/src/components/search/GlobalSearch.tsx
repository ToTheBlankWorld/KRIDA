import {
  Activity,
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
import { useMemo } from "react";
import { useNavigate } from "react-router";

import { useAuth } from "../../app/auth";
import { api } from "../../lib/api/client";
import type { Permission } from "../../lib/api/schemas";
import { GlassSearch, type GlassSearchItem, type GlassSearchLayer } from "../liquid-glass/glass-search";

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

/**
 * The top-bar command search: one field that looks in two real layers at once.
 *
 * Pages the signed-in operator may open are known up front; gaming PCs are
 * searched on the server (name/location) when a query is typed, so the PC layer
 * is genuine fleet data rather than a copied list. Empty and focused, the glass
 * field lets its layers bud off as droplets; typing melts them back and opens
 * the results. Choosing a result navigates there.
 */
export function GlobalSearch() {
  const navigate = useNavigate();
  const { can } = useAuth();

  const layers = useMemo<GlassSearchLayer[]>(() => {
    const pages: GlassSearchItem[] = PAGES.filter((page) =>
      page.permissions.some((permission) => can(permission)),
    ).map((page) => {
      const Icon = page.icon;
      return {
        value: page.value,
        label: page.label,
        description: page.description,
        icon: <Icon aria-hidden="true" />,
        keywords: [page.description],
      };
    });

    return [
      {
        value: "pages",
        label: "Pages",
        icon: <Search aria-hidden="true" />,
        items: pages,
      },
      {
        value: "pcs",
        label: "Gaming PCs",
        icon: <Monitor aria-hidden="true" />,
        search: async (query, signal) => {
          const term = query.trim();
          if (term === "") return [];
          try {
            const result = await api.pcs({ q: term, limit: 8, status: "all" });
            if (signal.aborted) return [];
            return result.pcs.map((pc) => ({
              value: pc.id,
              label: pc.name,
              description: `${pc.status === "online" ? "Online" : "Offline"}${
                pc.location === null ? "" : ` · ${pc.location}`
              }`,
              icon: <Monitor aria-hidden="true" />,
              keywords: [pc.location ?? "", pc.status],
            }));
          } catch {
            return [];
          }
        },
      },
    ];
  }, [can]);

  return (
    <GlassSearch
      label="Search pages and gaming PCs"
      placeholder="Search or jump to…"
      className="w-56 xl:w-64"
      layers={layers}
      layersAfter={550}
      limit={7}
      empty="Nothing matches that search"
      onAction={(item, layer) => {
        if (layer.value === "pages") void navigate(item.value);
        else void navigate(`/pcs/${item.value}`);
      }}
    />
  );
}

export default GlobalSearch;
