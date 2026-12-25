import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Download, MoreHorizontal, PackagePlus, Package, Upload, X } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";
import { Toolbar } from "glisse";
import { toast } from "../lib/toast";

import { useTheme } from "../app/theme";
import { Checkbox as GlassCheckbox } from "../components/liquid-glass/controls/Checkbox";
import {
  GlassDialog,
  GlassDialogClose,
  GlassDialogContent,
  GlassDialogDescription,
  GlassDialogFooter,
  GlassDialogTitle,
} from "../components/liquid-glass/glass-dialog";
import {
  GlassDropdownMenu,
  GlassDropdownMenuContent,
  GlassDropdownMenuItem,
  GlassDropdownMenuSeparator,
  GlassDropdownMenuTrigger,
} from "../components/liquid-glass/glass-dropdown-menu";
import { PageHeader } from "../components/PageHeader";
import { AssetStateBadge, ObservationBadge } from "../components/inventory/badges";
import { AssetDialog } from "../components/inventory/AssetDialog";
import { AssignDialog } from "../components/inventory/AssignDialog";
import { ImportDialog } from "../components/inventory/ImportDialog";
import { useAuth } from "../app/auth";
import { queryKeys } from "../app/query";
import { api, ApiRequestError, inventoryExportPath, inventoryTemplatePath } from "../lib/api/client";
import type { InventoryFilters, AssetSort } from "../lib/api/client";
import type { Asset, AssetState, DeviceCategory } from "../lib/api/schemas";
import { DEVICE_CATEGORIES } from "../lib/api/schemas";
import { formatRelative, humanise } from "../lib/format";
import { readNumberParam } from "../lib/urlFilters";
import { useUrlFilters } from "../lib/useUrlFilters";
import { Button } from "../components/ui/button";
import { GlassLinkButton } from "../components/ui/glass-link-button";
import { Menu, MenuItem, MenuLabel, MenuSeparator } from "../components/ui/menu";
import { Pagination } from "../components/ui/pagination";
import { TableSkeleton } from "../components/ui/loading-skeletons";
import { EmptyState, ErrorState } from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/data-table";
import { FilterBar, SearchInput, Select } from "../components/ui/toolbar";

const PAGE_SIZE = 25;

const SORTS: ReadonlyArray<AssetSort> = ["label", "category", "state", "assigned", "registered"];

const STATES = [
  { value: "all", label: "Any state" },
  { value: "in_stock", label: "In stock" },
  { value: "assigned", label: "Assigned" },
  { value: "retired", label: "Retired" },
] as const;

function sortOrLabel(value: string): AssetSort {
  return SORTS.find((sort) => sort === value) ?? "label";
}

function stateOrAll(value: string): AssetState | "all" {
  return value === "in_stock" || value === "assigned" || value === "retired" ? value : "all";
}

function categoryOrAll(value: string): DeviceCategory | "all" {
  return DEVICE_CATEGORIES.find((category) => category === value) ?? "all";
}

/**
 * The asset register.
 *
 * The register holds what the venue owns; the fleet holds what the machines
 * report. Neither is wrong, and the gap between them is the useful part: a unit
 * that is assigned here but reported nowhere is missing, and a unit in stock that
 * an agent can see was never assigned. Those two rows are why the screen exists,
 * so "needs attention" is a filter rather than a badge the operator has to scan
 * for.
 */
export function InventoryPage() {
  const { can } = useAuth();
  const { theme } = useTheme();
  const queryClient = useQueryClient();
  const { params, get, set } = useUrlFilters();

  const canManage = can("manage_devices");
  const canExport = can("export_data");

  const search = get("q");
  const category = categoryOrAll(get("category"));
  const state = stateOrAll(get("state"));
  const attention = get("attention") === "true";
  const pcId = get("pc_id");
  const sort = sortOrLabel(get("sort"));
  const dir = get("dir") === "desc" ? "desc" : "asc";
  const offset = readNumberParam(params, "offset", 0);

  const filters: InventoryFilters = {
    q: search === "" ? undefined : search,
    category: category === "all" ? undefined : category,
    state: state === "all" ? undefined : state,
    pcId: pcId === "" ? undefined : pcId,
    attention: attention ? true : undefined,
    sort,
    dir,
    limit: PAGE_SIZE,
    offset,
  };
  const assets = useQuery({
    queryKey: queryKeys.inventory(filters),
    queryFn: () => api.inventory(filters),
  });

  const [registerOpen, setRegisterOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [editing, setEditing] = useState<Asset | null>(null);
  const [assigning, setAssigning] = useState<Asset | null>(null);
  const [retiring, setRetiring] = useState<Asset | null>(null);

  const retire = useMutation({
    mutationFn: (asset: Asset) => api.retireAsset(asset.id),
    onSuccess: async (saved) => {
      toast.success(`${saved.label} retired`);
      await queryClient.invalidateQueries({ queryKey: ["inventory"] });
      await queryClient.invalidateQueries({ queryKey: ["pc"] });
      setRetiring(null);
    },
    onError: (error) => {
      toast.error(
        error instanceof ApiRequestError ? error.message : "The peripheral could not be retired.",
      );
    },
  });

  const filtered = search !== "" || category !== "all" || state !== "all" || attention || pcId !== "";

  const sortBy = (column: AssetSort, defaultDir: "asc" | "desc" = "asc") => {
    const nextDir = column === sort ? (dir === "asc" ? "desc" : "asc") : defaultDir;
    set({ sort: column === "label" && nextDir === "asc" ? null : column, dir: nextDir, offset: 0 });
  };

  const unassign = (asset: Asset) => {
    void api
      .unassignAsset(asset.id)
      .then(async () => {
        toast.success(`${asset.label} is back in stock`);
        await queryClient.invalidateQueries({ queryKey: ["inventory"] });
        await queryClient.invalidateQueries({ queryKey: ["pc"] });
      })
      .catch((error: unknown) => {
        toast.error(
          error instanceof ApiRequestError
            ? error.message
            : "The peripheral could not be unassigned.",
        );
      });
  };

  const restore = (asset: Asset) => {
    void api
      .restoreAsset(asset.id)
      .then(async () => {
        toast.success(`${asset.label} is back in stock`);
        await queryClient.invalidateQueries({ queryKey: ["inventory"] });
        await queryClient.invalidateQueries({ queryKey: ["pc"] });
      })
      .catch((error: unknown) => {
        toast.error(
          error instanceof ApiRequestError
            ? error.message
            : "The peripheral could not be restored.",
        );
      });
  };

  return (
    <>
      <PageHeader
        title="Inventory"
        description="Equipment the venue owns, and where the fleet says it is. A serial number is what lets the register match a unit across machines."
        actions={
          <Toolbar
            aria-label="Inventory actions"
            items={[
              ...(canExport
                ? [
                    <GlassLinkButton key="export" variant="secondary" size="sm">
                      <a href={inventoryExportPath(filters)} download>
                        <Download className="size-3.5" aria-hidden="true" />
                        Export CSV
                      </a>
                    </GlassLinkButton>,
                  ]
                : []),
              ...(canManage
                ? [
                    <GlassDropdownMenu key="data">
                      <GlassDropdownMenuTrigger className="h-8! px-3.5! text-xs!">
                        <Upload className="size-3.5" aria-hidden="true" />
                        Data
                      </GlassDropdownMenuTrigger>
                      <GlassDropdownMenuContent align="end">
                        <GlassDropdownMenuItem onSelect={() => setImportOpen(true)}>
                          <Upload className="size-4" aria-hidden="true" />
                          Import CSV
                        </GlassDropdownMenuItem>
                        <GlassDropdownMenuItem
                          onSelect={() => {
                            const link = document.createElement("a");
                            link.href = inventoryTemplatePath();
                            link.download = "";
                            link.click();
                          }}
                        >
                          <Download className="size-4" aria-hidden="true" />
                          Download CSV template
                        </GlassDropdownMenuItem>
                        <GlassDropdownMenuSeparator />
                        <GlassDropdownMenuItem disabled>
                          Imports only add units
                        </GlassDropdownMenuItem>
                      </GlassDropdownMenuContent>
                    </GlassDropdownMenu>,
                    <Button
                      key="register"
                      size="sm"
                      onClick={() => setRegisterOpen(true)}
                    >
                      <PackagePlus className="size-3.5" aria-hidden="true" />
                      Register
                    </Button>,
                  ]
                : []),
            ]}
          />
        }
      />

      <FilterBar label="Filter the inventory">
        <SearchInput
          label="Search the inventory"
          placeholder="Label or serial"
          value={search}
          onChange={(value) => set({ q: value, offset: 0 })}
          className="w-56"
        />
        <Select
          label="Category"
          value={category}
          options={[
            { value: "all", label: "Any category" },
            ...DEVICE_CATEGORIES.map((code) => ({ value: code, label: humanise(code) })),
          ]}
          onChange={(value) =>
            set({ category: value === "all" ? null : value, offset: 0 })
          }
        />
        <Select
          label="State"
          value={state}
          options={STATES}
          onChange={(value) => set({ state: value === "all" ? null : value, offset: 0 })}
        />
        <div className="px-1">
          <GlassCheckbox
            checked={attention}
            onChange={(checked) => set({ attention: checked ? "true" : null, offset: 0 })}
            label="Needs attention"
            size="sm"
            color={theme === "dark" ? "#57c7ff" : "#0b5fd0"}
          />
        </div>
        {filtered && (
          <Button
            variant="ghost"
            size="sm"
            onClick={() =>
              set({
                q: null,
                category: null,
                state: null,
                attention: null,
                pc_id: null,
                offset: 0,
              })
            }
          >
            <X className="size-3.5" aria-hidden="true" />
            Clear filters
          </Button>
        )}
        {assets.data !== undefined && (
          <span className="ml-auto text-xs text-muted" role="status">
            {assets.data.total} {assets.data.total === 1 ? "unit" : "units"}
          </span>
        )}
      </FilterBar>

      {assets.data !== undefined &&
        canExport &&
        assets.data.total > assets.data.export_limit && (
          <p className="mb-3 text-xs text-warning" role="status">
            This filter matches {assets.data.total.toLocaleString()} units. The CSV export stops at{" "}
            {assets.data.export_limit.toLocaleString()} rows and marks a shortened file with a
            TRUNCATED row, so narrow the filters before exporting.
          </p>
        )}

      {assets.isPending ? (
        <TableSkeleton label="Loading the inventory" rows={8} />
      ) : assets.error !== null && assets.error !== undefined ? (
        <ErrorState error={assets.error} onRetry={() => void assets.refetch()} />
      ) : assets.data.assets.length === 0 ? (
        <EmptyState
          icon={<Package className="size-6" />}
          title={
            filtered ? "No unit matches these filters" : "Nothing is registered yet"
          }
          description={
            filtered
              ? "Nothing matches the current search, category, state, PC and attention filter."
              : "Register the mice, keyboards and headsets the venue owns so the fleet can confirm where each one is."
          }
          action={
            filtered ? (
              <Button
                variant="secondary"
                size="sm"
                onClick={() =>
                  set({
                    q: null,
                    category: null,
                    state: null,
                    attention: null,
                    pc_id: null,
                    offset: 0,
                  })
                }
              >
                Clear filters
              </Button>
            ) : canManage ? (
              <Button variant="secondary" size="sm" onClick={() => setRegisterOpen(true)}>
                Register the first unit
              </Button>
            ) : undefined
          }
        />
      ) : (
        <div className="panel overflow-hidden">
          <Table>
            <Thead>
              <tr>
                <Th sort={sort === "label" ? dir : undefined} onSort={() => sortBy("label")}>
                  Peripheral
                </Th>
                <Th
                  className="w-32"
                  sort={sort === "category" ? dir : undefined}
                  onSort={() => sortBy("category")}
                >
                  Category
                </Th>
                <Th
                  className="w-28"
                  sort={sort === "state" ? dir : undefined}
                  onSort={() => sortBy("state")}
                >
                  State
                </Th>
                <Th className="w-44">Observation</Th>
                <Th
                  className="w-40"
                  sort={sort === "assigned" ? dir : undefined}
                  onSort={() => sortBy("assigned", "desc")}
                >
                  Assigned to
                </Th>
                <Th
                  className="w-28"
                  sort={sort === "registered" ? dir : undefined}
                  onSort={() => sortBy("registered", "desc")}
                >
                  Registered
                </Th>
                {canManage && (
                  <Th className="w-12">
                    <span className="sr-only">Actions</span>
                  </Th>
                )}
              </tr>
            </Thead>
            <Tbody>
              {assets.data.assets.map((asset) => (
                <Tr key={asset.id}>
                  <Td className="whitespace-nowrap">
                    <span className="block text-sm font-medium text-text">{asset.label}</span>
                    <span className="numeric mt-0.5 block text-[11px] text-muted">
                      {asset.serial ?? "No serial"}
                    </span>
                  </Td>
                  <Td>
                    <span className="text-xs text-muted">{humanise(asset.category)}</span>
                  </Td>
                  <Td>
                    <AssetStateBadge state={asset.state} />
                  </Td>
                  <Td>
                    <div className="flex flex-wrap items-center gap-1.5">
                      <ObservationBadge observation={asset.observation} />
                      {asset.seen_pc_count > 1 && (
                        <span
                          className="text-[11px] text-muted"
                          title="More than one PC reports this serial"
                        >
                          on {asset.seen_pc_count} PCs
                        </span>
                      )}
                    </div>
                  </Td>
                  <Td className="whitespace-nowrap">
                    {asset.pc_id === null ? (
                      <span className="text-xs text-muted">In stock</span>
                    ) : (
                      <Link
                        to={`/pcs/${asset.pc_id}`}
                        className="text-xs text-muted hover:text-text focus-visible:outline-none focus-visible:underline"
                      >
                        {asset.pc_name}
                      </Link>
                    )}
                  </Td>
                  <Td>
                    <span className="text-xs text-muted">{formatRelative(asset.created_at)}</span>
                  </Td>
                  {canManage && (
                    <Td>
                      {/* Radix portals the row menu to <body>; an in-place menu
                          would be clipped by the table's horizontal scroller. */}
                      <Menu
                        label={`Actions for ${asset.label}`}
                        trigger={
                          <Button
                            variant="ghost"
                            size="icon-sm"
                            aria-label={`Actions for ${asset.label}`}
                          >
                            <MoreHorizontal className="size-4" aria-hidden="true" />
                          </Button>
                        }
                      >
                        <MenuLabel>{asset.label}</MenuLabel>
                        <MenuItem onSelect={() => setEditing(asset)}>Edit details</MenuItem>
                        {asset.state !== "retired" && (
                          <MenuItem onSelect={() => setAssigning(asset)}>
                            {asset.pc_id === null ? "Assign to a PC" : "Reassign"}
                          </MenuItem>
                        )}
                        <MenuSeparator />
                        {asset.pc_id !== null && asset.state !== "retired" && (
                          <MenuItem onSelect={() => unassign(asset)}>Unassign</MenuItem>
                        )}
                        {asset.state === "retired" ? (
                          <MenuItem onSelect={() => restore(asset)}>Restore to stock</MenuItem>
                        ) : (
                          <MenuItem danger onSelect={() => setRetiring(asset)}>
                            Retire
                          </MenuItem>
                        )}
                      </Menu>
                    </Td>
                  )}
                </Tr>
              ))}
            </Tbody>
          </Table>
          <Pagination
            total={assets.data.total}
            limit={assets.data.limit}
            offset={assets.data.offset}
            onChange={(next) => set({ offset: next === 0 ? null : next })}
            noun="units"
          />
        </div>
      )}

      {importOpen && (
        <ImportDialog
          onOpenChange={(open) => {
            if (!open) setImportOpen(false);
          }}
        />
      )}

      {registerOpen && (
        <AssetDialog
          onOpenChange={(open) => {
            if (!open) setRegisterOpen(false);
          }}
        />
      )}

      {editing !== null && (
        <AssetDialog
          asset={editing}
          onOpenChange={(open) => {
            if (!open) setEditing(null);
          }}
        />
      )}

      {assigning !== null && (
        <AssignDialog
          asset={assigning}
          onOpenChange={(open) => {
            if (!open) setAssigning(null);
          }}
        />
      )}

      <GlassDialog
        alert
        open={retiring !== null}
        onOpenChange={(open) => {
          if (!open && !retire.isPending) setRetiring(null);
        }}
      >
        <GlassDialogContent>
          <GlassDialogTitle>
            {retiring === null ? "Retire peripheral" : `Retire ${retiring.label}?`}
          </GlassDialogTitle>
          <GlassDialogDescription>
            A retired unit leaves the register&apos;s working set but keeps its history. It must be
            unassigned first.
          </GlassDialogDescription>
          <p className="px-1 text-xs leading-relaxed text-muted">
            Nothing is deleted. The audit trail keeps every change, and a unit retired by mistake
            can be restored to stock.
          </p>
          <GlassDialogFooter>
            <GlassDialogClose disabled={retire.isPending}>Cancel</GlassDialogClose>
            <GlassDialogClose
              variant="solid"
              disabled={retire.isPending}
              action={async () => {
                if (retiring !== null) await retire.mutateAsync(retiring);
              }}
            >
              {retire.isPending ? "Retiring…" : "Retire"}
            </GlassDialogClose>
          </GlassDialogFooter>
        </GlassDialogContent>
      </GlassDialog>
    </>
  );
}
