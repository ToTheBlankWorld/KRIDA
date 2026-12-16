import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { createQueryClient } from "../../app/query";
import { api } from "../../lib/api/client";
import type * as ApiClient from "../../lib/api/client";
import type { AlertRule } from "../../lib/api/schemas";
import { RuleDialog } from "./RuleDialog";

vi.mock("../../lib/api/client", async (importOriginal) => {
  const actual = await importOriginal<typeof ApiClient>();
  return {
    ...actual,
    api: {
      ...actual.api,
      updateAlertRule: vi.fn(),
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
  vi.clearAllMocks();
  vi.mocked(api.updateAlertRule).mockResolvedValue({
    ...RULE,
    severity: "info",
    session_severity: "warning",
  });
});

describe("RuleDialog", () => {
  it("shows both severity contexts and saves the operator's changes", async () => {
    const user = userEvent.setup();
    const onOpenChange = vi.fn();
    render(
      <QueryClientProvider client={createQueryClient()}>
        <RuleDialog rule={RULE} onOpenChange={onOpenChange} />
      </QueryClientProvider>,
    );

    const outside = screen.getByLabelText("Severity outside a session");
    const during = screen.getByLabelText("Severity during a session");
    expect(outside).toHaveValue("warning");
    expect(during).toHaveValue("critical");

    await user.selectOptions(outside, "info");
    await user.selectOptions(during, "warning");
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
});
