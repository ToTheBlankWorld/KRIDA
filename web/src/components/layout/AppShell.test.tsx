import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { api, ApiRequestError } from "../../lib/api/client";
import { createQueryClient } from "../../app/query";
import { AppShell } from "./AppShell";
import { TooltipProvider } from "../ui/tooltip";

vi.mock("../../lib/api/client", () => ({
  api: {
    health: vi.fn().mockResolvedValue({ status: "ok", version: "1.0.0", protocol_version: 1 }),
    changePassword: vi.fn().mockResolvedValue({ status: "ok" }),
  },
  ApiRequestError: class ApiRequestError extends Error {
    readonly status: number;
    readonly code: string;
    constructor(status: number, code: string, message: string) {
      super(message);
      this.name = "ApiRequestError";
      this.status = status;
      this.code = code;
    }
  },
}));

const authState = vi.hoisted(() => ({
  permissions: [
    "view_fleet",
    "view_audit",
    "manage_settings",
    "manage_inventory",
    "manage_users",
    "manage_devices",
  ] as string[],
}));

vi.mock("../../app/auth", () => ({
  useAuth: () => ({
    session: {
      user: {
        id: "018f0000-0000-7000-8000-000000000001",
        email: "owner@venue.local",
        display_name: "Venue Owner",
        role: "owner",
      },
      permissions: authState.permissions,
    },
    can: (permission: string) => authState.permissions.includes(permission),
    logout: vi.fn().mockResolvedValue(undefined),
  }),
}));

vi.mock("../../app/theme", () => ({
  useTheme: () => ({ theme: "dark", toggleTheme: vi.fn() }),
}));

vi.mock("../../app/live", () => ({
  useLive: () => ({ state: "open", lastMessageAt: null, reconnects: 0 }),
}));

function renderShell() {
  return render(
    <QueryClientProvider client={createQueryClient()}>
      <TooltipProvider>
        <MemoryRouter initialEntries={["/"]}>
          <AppShell>
            <h1>Overview</h1>
          </AppShell>
        </MemoryRouter>
      </TooltipProvider>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  authState.permissions = [
    "view_fleet",
    "view_audit",
    "manage_settings",
    "manage_inventory",
    "manage_users",
    "manage_devices",
  ];
});

describe("AppShell mobile navigation", () => {
  it("opens the drawer as a modal, moves focus inside and closes on Escape", async () => {
    const user = userEvent.setup();
    renderShell();

    const trigger = screen.getByRole("button", { name: "Open navigation" });
    expect(trigger).toHaveAttribute("aria-expanded", "false");

    await user.click(trigger);

    const drawer = await screen.findByRole("dialog", { name: "Navigation" });
    expect(drawer).toHaveAttribute("aria-modal", "true");
    expect(trigger).toHaveAttribute("aria-expanded", "true");
    expect(trigger).toHaveAttribute("aria-controls", "mobile-navigation");

    const close = within(drawer).getByRole("button", { name: "Close navigation" });
    await waitFor(() => {
      expect(close).toHaveFocus();
    });

    // Shift+Tab from the first control wraps to the last focusable entry.
    await user.tab({ shift: true });
    expect(drawer).toContainElement(document.activeElement as HTMLElement);

    await user.keyboard("{Escape}");

    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Navigation" })).not.toBeInTheDocument();
    });
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    await waitFor(() => {
      expect(trigger).toHaveFocus();
    });
  });

  it("restores focus to the menu button when the drawer is dismissed with its button", async () => {
    const user = userEvent.setup();
    renderShell();

    const trigger = screen.getByRole("button", { name: "Open navigation" });
    await user.click(trigger);
    const drawer = await screen.findByRole("dialog", { name: "Navigation" });

    await user.click(within(drawer).getByRole("button", { name: "Close navigation" }));

    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Navigation" })).not.toBeInTheDocument();
    });
    await waitFor(() => {
      expect(trigger).toHaveFocus();
    });
  });
});

describe("AppShell account menu", () => {
  it("changes the signed-in operator's password from the account menu", async () => {
    const user = userEvent.setup();
    renderShell();

    await user.click(screen.getByRole("button", { name: /Account menu/ }));
    await user.click(await screen.findByRole("menuitem", { name: /Change password/ }));

    const dialog = await screen.findByRole("dialog", { name: "Change password" });
    await user.type(within(dialog).getByLabelText("Current password"), "old-password-123");
    await user.type(within(dialog).getByLabelText("New password"), "new-password-456");
    await user.type(within(dialog).getByLabelText("Confirm new password"), "new-password-456");
    await user.click(within(dialog).getByRole("button", { name: "Change password" }));

    await waitFor(() => {
      expect(api.changePassword).toHaveBeenCalledWith("old-password-123", "new-password-456");
    });
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Change password" })).not.toBeInTheDocument();
    });
  });

  it("shows administration to an operator who can manage users or devices", () => {
    renderShell();

    expect(screen.getAllByRole("link", { name: "Administration" }).length).toBeGreaterThan(0);
  });

  it("hides administration when the operator holds neither administration permission", async () => {
    authState.permissions = ["view_fleet", "view_audit"];
    const user = userEvent.setup();
    renderShell();

    expect(screen.queryAllByRole("link", { name: "Administration" })).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: /Account menu/ }));
    expect(await screen.findByRole("menuitem", { name: /Change password/ })).toBeInTheDocument();
  });

  it("shows the server's refusal when the change-password request fails", async () => {
    vi.mocked(api.changePassword).mockRejectedValueOnce(
      new ApiRequestError(400, "invalid_current_password", "The current password is not correct."),
    );
    const user = userEvent.setup();
    renderShell();

    await user.click(screen.getByRole("button", { name: /Account menu/ }));
    await user.click(await screen.findByRole("menuitem", { name: /Change password/ }));
    const dialog = await screen.findByRole("dialog", { name: "Change password" });
    await user.type(within(dialog).getByLabelText("Current password"), "wrong-password-123");
    await user.type(within(dialog).getByLabelText("New password"), "new-password-456");
    await user.type(within(dialog).getByLabelText("Confirm new password"), "new-password-456");
    await user.click(within(dialog).getByRole("button", { name: "Change password" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "The current password is not correct.",
    );
  });
});
