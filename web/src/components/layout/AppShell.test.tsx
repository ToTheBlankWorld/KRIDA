import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { createQueryClient } from "../../app/query";
import { AppShell } from "./AppShell";
import { TooltipProvider } from "../ui/tooltip";

vi.mock("../../lib/api/client", () => ({
  api: {
    health: vi.fn().mockResolvedValue({ status: "ok", version: "1.0.0", protocol_version: 1 }),
  },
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
      permissions: ["view_fleet", "view_audit", "manage_settings", "manage_inventory"],
    },
    can: () => true,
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
