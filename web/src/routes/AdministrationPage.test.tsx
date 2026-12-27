import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";

import { createQueryClient } from "../app/query";
import { api, ApiRequestError } from "../lib/api/client";
import type * as ApiClient from "../lib/api/client";
import type { EnrollmentToken, UserSummary } from "../lib/api/schemas";
import { AdministrationPage } from "./AdministrationPage";

jest.mock("../lib/api/client", () => {
  const actual = jest.requireActual<typeof ApiClient>("../lib/api/client");
  return {
    ...actual,
    api: {
      ...actual.api,
      users: jest.fn(),
      createUser: jest.fn(),
      deactivateUser: jest.fn(),
      enrollmentTokens: jest.fn(),
      createEnrollmentToken: jest.fn(),
    },
  };
});

const mockAuthState = {
  permissions: ["manage_users", "manage_devices"] as string[],
};

jest.mock("../app/auth", () => ({
  useAuth: () => ({
    session: {
      user: {
        id: "018f0000-0000-7000-8000-000000000001",
        email: "owner@venue.local",
        display_name: "Venue Owner",
        role: "owner",
      },
      permissions: mockAuthState.permissions,
    },
    can: (permission: string) => mockAuthState.permissions.includes(permission),
  }),
}));

const OWNER: UserSummary = {
  id: "018f0000-0000-7000-8000-000000000001",
  email: "owner@venue.local",
  display_name: "Venue Owner",
  role: "owner",
  is_active: true,
  created_at: "2026-01-01T10:00:00Z",
  last_login_at: "2026-12-15T10:00:00Z",
};

const TECHNICIAN: UserSummary = {
  id: "018f0000-0000-7000-8000-000000000002",
  email: "desk@venue.local",
  display_name: "Desk Tech",
  role: "technician",
  is_active: true,
  created_at: "2026-02-01T10:00:00Z",
  last_login_at: null,
};

const TOKEN: EnrollmentToken = {
  id: "018f0000-0000-7000-8000-000000000003",
  label: "Floor 2 – PC-12",
  expires_at: "2026-12-17T10:00:00Z",
  used_at: null,
  created_at: "2026-12-16T10:00:00Z",
  state: "pending",
};

function renderPage() {
  return render(
    <QueryClientProvider client={createQueryClient()}>
      <MemoryRouter>
        <AdministrationPage />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  jest.clearAllMocks();
  mockAuthState.permissions = ["manage_users", "manage_devices"];
  jest.mocked(api.users).mockResolvedValue({ users: [OWNER, TECHNICIAN] });
  jest.mocked(api.enrollmentTokens).mockResolvedValue({ tokens: [TOKEN] });
  jest.mocked(api.createUser).mockResolvedValue({
    id: "018f0000-0000-7000-8000-000000000004",
    email: "new@venue.local",
    role: "manager",
  });
  jest.mocked(api.deactivateUser).mockResolvedValue({ status: "ok" });
  jest.mocked(api.createEnrollmentToken).mockResolvedValue({
    id: "018f0000-0000-7000-8000-000000000005",
    label: "Floor 1 – PC-04",
    token: "one-time-enrolment-secret",
    expires_at: "2026-12-18T10:00:00Z",
  });
});

describe("administration page", () => {
  it("lists operators and enrolment tokens for an owner", async () => {
    const user = userEvent.setup();
    renderPage();

    expect(await screen.findByText("Desk Tech")).toBeInTheDocument();
    expect(screen.getByText("Owner")).toBeInTheDocument();
    expect(screen.getByText("Current account")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Deactivate" })).toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: "Enrolment tokens" }));
    expect(await screen.findByText("Floor 2 – PC-12")).toBeInTheDocument();
    expect(screen.getByText("Pending")).toBeInTheDocument();
  });

  it("creates an operator with the selected role", async () => {
    const user = userEvent.setup();
    renderPage();
    await screen.findByText("Desk Tech");

    await user.click(screen.getByRole("button", { name: "New operator" }));
    const dialog = await screen.findByRole("dialog", { name: "New operator" });
    await user.type(within(dialog).getByLabelText("Display name"), "New Person");
    await user.type(within(dialog).getByLabelText("Email"), "New@Venue.local");
    await user.click(within(dialog).getByRole("combobox", { name: "Role" }));
    await user.click(await screen.findByRole("option", { name: "Manager" }));
    await user.type(within(dialog).getByLabelText("Initial password"), "a-long-initial-password");
    await user.click(within(dialog).getByRole("button", { name: "Create operator" }));

    await waitFor(() => {
      expect(api.createUser).toHaveBeenCalledWith({
        email: "new@venue.local",
        displayName: "New Person",
        password: "a-long-initial-password",
        role: "manager",
      });
    });
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "New operator" })).not.toBeInTheDocument();
    });
  });

  it("shows the server's refusal when the email is already taken", async () => {
    jest.mocked(api.createUser).mockRejectedValueOnce(
      new ApiRequestError(409, "email_taken", "An account with that email already exists."),
    );
    const user = userEvent.setup();
    renderPage();
    await screen.findByText("Desk Tech");

    await user.click(screen.getByRole("button", { name: "New operator" }));
    const dialog = await screen.findByRole("dialog", { name: "New operator" });
    await user.type(within(dialog).getByLabelText("Display name"), "New Person");
    await user.type(within(dialog).getByLabelText("Email"), "desk@venue.local");
    await user.type(within(dialog).getByLabelText("Initial password"), "a-long-initial-password");
    await user.click(within(dialog).getByRole("button", { name: "Create operator" }));

    expect(
      await within(dialog).findByText("An account with that email already exists."),
    ).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "New operator" })).toBeInTheDocument();
  });

  it("deactivates an operator and refreshes the list", async () => {
    jest.mocked(api.users)
      .mockResolvedValueOnce({ users: [OWNER, TECHNICIAN] })
      .mockResolvedValue({ users: [OWNER, { ...TECHNICIAN, is_active: false }] });
    const user = userEvent.setup();
    renderPage();
    await screen.findByText("Desk Tech");

    await user.click(screen.getByRole("button", { name: "Deactivate" }));
    const dialog = await screen.findByRole("dialog", { name: "Deactivate operator" });
    expect(within(dialog).getByText(/desk@venue\.local/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Deactivate account" }));

    await waitFor(() => {
      expect(api.deactivateUser).toHaveBeenCalledWith(TECHNICIAN.id);
    });
    expect(await screen.findByText("Deactivated")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Deactivate" })).not.toBeInTheDocument();
  });

  it("shows a newly created enrolment token once and discards it on close", async () => {
    const user = userEvent.setup();
    renderPage();
    await screen.findByText("Desk Tech");
    await user.click(screen.getByRole("tab", { name: "Enrolment tokens" }));
    await screen.findByText("Floor 2 – PC-12");

    await user.click(screen.getByRole("button", { name: "New token" }));
    const createDialog = await screen.findByRole("dialog", { name: "New enrolment token" });
    await user.type(within(createDialog).getByLabelText("Label"), "Floor 1 – PC-04");
    const hours = within(createDialog).getByLabelText("Lifetime (hours)");
    await user.clear(hours);
    await user.type(hours, "48");
    await user.click(within(createDialog).getByRole("button", { name: "Create token" }));

    await waitFor(() => {
      expect(api.createEnrollmentToken).toHaveBeenCalledWith({
        label: "Floor 1 – PC-04",
        hours: 48,
      });
    });
    const reveal = await screen.findByRole("dialog", { name: "Enrolment token created" });
    expect(within(reveal).getByLabelText("Enrolment token")).toHaveValue(
      "one-time-enrolment-secret",
    );

    await user.click(within(reveal).getByRole("button", { name: "Done" }));
    await waitFor(() => {
      expect(
        screen.queryByRole("dialog", { name: "Enrolment token created" }),
      ).not.toBeInTheDocument();
    });
    expect(screen.queryByDisplayValue("one-time-enrolment-secret")).not.toBeInTheDocument();
  });

  it("shows only the token card to an operator without manage_users", async () => {
    mockAuthState.permissions = ["view_fleet", "manage_devices"];
    renderPage();

    expect(await screen.findByText("Floor 2 – PC-12")).toBeInTheDocument();
    expect(screen.queryByText("Operator accounts")).not.toBeInTheDocument();
    expect(api.users).not.toHaveBeenCalled();
  });

  it("explains the refusal to an operator with neither permission", async () => {
    mockAuthState.permissions = ["view_fleet"];
    renderPage();

    expect(await screen.findByText("You do not have access")).toBeInTheDocument();
    expect(api.users).not.toHaveBeenCalled();
    expect(api.enrollmentTokens).not.toHaveBeenCalled();
  });
});
