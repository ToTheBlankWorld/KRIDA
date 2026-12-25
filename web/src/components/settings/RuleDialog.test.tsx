import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { createQueryClient } from "../../app/query";
import { ThemeProvider } from "../../app/theme";
import { api } from "../../lib/api/client";
import type * as ApiClient from "../../lib/api/client";
import type { AlertRule } from "../../lib/api/schemas";
import { RuleDialog } from "./RuleDialog";

jest.mock("../../lib/api/client", () => {
  const actual = jest.requireActual<typeof ApiClient>("../../lib/api/client");
  return {
    ...actual,
    api: {
      ...actual.api,
      updateAlertRule: jest.fn(),
    },
  };
});

const RULE: AlertRule = {
  kind: "peripheral_removed",
  title: "Peripheral removed",
  severity: "warning",
  session_severity: "critical",
  default_severity: "warning",
  default_session_severity: "critical",
  verification_secs: 20,
  cooldown_secs: 300,
  enabled: true,
  updated_at: "2026-12-16T10:00:00Z",
};

beforeEach(() => {
  jest.clearAllMocks();
  jest.mocked(api.updateAlertRule).mockResolvedValue({
    ...RULE,
    severity: "info",
    session_severity: "warning",
  });
});

describe("RuleDialog", () => {
  it("shows both severity contexts and saves the operator's changes", async () => {
    const user = userEvent.setup();
    const onOpenChange = jest.fn();
    render(
      <ThemeProvider>
        <QueryClientProvider client={createQueryClient()}>
          <RuleDialog rule={RULE} onOpenChange={onOpenChange} />
        </QueryClientProvider>
      </ThemeProvider>,
    );

    const outside = screen.getByRole("radiogroup", { name: "Severity outside a session" });
    const during = screen.getByRole("radiogroup", { name: "Severity during a session" });
    expect(within(outside).getByRole("radio", { name: "Warning" })).toBeChecked();
    expect(within(during).getByRole("radio", { name: "Critical" })).toBeChecked();

    await user.click(within(outside).getByRole("radio", { name: "Info" }));
    await user.click(within(during).getByRole("radio", { name: "Warning" }));
    await user.click(screen.getByRole("button", { name: "Save rule" }));

    await waitFor(() => {
      expect(api.updateAlertRule).toHaveBeenCalledWith("peripheral_removed", {
        severity: "info",
        sessionSeverity: "warning",
        verificationSecs: 20,
        cooldownSecs: 300,
        enabled: true,
      });
    });
    await waitFor(() => {
      expect(onOpenChange).toHaveBeenCalledWith(false);
    });
  });

  it("keeps exact whole-second inputs and rejects values outside the server's limits", async () => {
    const user = userEvent.setup();
    render(
      <ThemeProvider>
        <QueryClientProvider client={createQueryClient()}>
          <RuleDialog rule={RULE} onOpenChange={jest.fn()} />
        </QueryClientProvider>
      </ThemeProvider>,
    );

    const verification = screen.getByLabelText("Verification (seconds)");
    const cooldown = screen.getByLabelText("Cooldown (seconds)");
    const save = screen.getByRole("button", { name: "Save rule" });

    await user.clear(verification);
    await user.type(verification, "4000");
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Enter a whole number from 0 to 3600.",
    );
    expect(save).toBeDisabled();

    await user.clear(verification);
    await user.type(verification, "45");
    await user.clear(cooldown);
    await user.type(cooldown, "7200");
    expect(save).toBeEnabled();
    await user.click(save);

    await waitFor(() => {
      expect(api.updateAlertRule).toHaveBeenCalledWith("peripheral_removed", {
        severity: "warning",
        sessionSeverity: "critical",
        verificationSecs: 45,
        cooldownSecs: 7200,
        enabled: true,
      });
    });
  });

  it("rejects a non-numeric cooldown instead of silently saving the old value", async () => {
    const user = userEvent.setup();
    render(
      <ThemeProvider>
        <QueryClientProvider client={createQueryClient()}>
          <RuleDialog rule={RULE} onOpenChange={jest.fn()} />
        </QueryClientProvider>
      </ThemeProvider>,
    );

    const cooldown = screen.getByLabelText("Cooldown (seconds)");
    await user.clear(cooldown);
    await user.type(cooldown, "5m");

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Enter a whole number from 0 to 86400.",
    );
    expect(screen.getByRole("button", { name: "Save rule" })).toBeDisabled();
    expect(api.updateAlertRule).not.toHaveBeenCalled();
  });
});
