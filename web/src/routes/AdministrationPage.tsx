import { useQuery } from "@tanstack/react-query";
import { KeyRound, Plus, Users } from "lucide-react";
import { useState } from "react";

import { useAuth } from "../app/auth";
import { queryKeys } from "../app/query";
import { GlassButton } from "../components/liquid-glass/glass-button";
import { GlassTabBar, type GlassTabBarItem } from "../components/liquid-glass/glass-tab-bar";
import { PageHeader } from "../components/PageHeader";
import { CreateTokenDialog } from "../components/administration/CreateTokenDialog";
import { CreateUserDialog } from "../components/administration/CreateUserDialog";
import { DeactivateUserDialog } from "../components/administration/DeactivateUserDialog";
import { TokenRevealDialog } from "../components/administration/TokenRevealDialog";
import { Badge } from "../components/ui/badge";
import type { BadgeTone } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Card, CardHeader } from "../components/ui/panel";
import {
  EmptyState,
  ErrorState,
  LoadingState,
  PermissionDenied,
} from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/data-table";
import { api } from "../lib/api/client";
import type {
  CreatedEnrollmentToken,
  EnrollmentTokenState,
  Role,
  UserSummary,
} from "../lib/api/schemas";
import { formatDate, formatDateTime, humanise } from "../lib/format";

const ROLE_TONE: Record<Role, BadgeTone> = {
  owner: "accent",
  manager: "info",
  technician: "neutral",
  viewer: "neutral",
};

const TOKEN_TONE: Record<EnrollmentTokenState, BadgeTone> = {
  pending: "info",
  used: "success",
  expired: "warning",
};

/**
 * Administration: operator accounts, enrolment tokens and the audit trail of
 * both.
 *
 * The screen is split by permission, not by role name. The server enforces the
 * same permissions on every request; hiding a card only keeps the page honest
 * about what this operator can use.
 */
export function AdministrationPage() {
  const { can } = useAuth();
  const canManageUsers = can("manage_users");
  const canManageDevices = can("manage_devices");
  const [section, setSection] = useState<"accounts" | "tokens">(
    canManageUsers ? "accounts" : "tokens",
  );
  const items: ReadonlyArray<GlassTabBarItem<"accounts" | "tokens">> = [
    ...(canManageUsers
      ? [{ value: "accounts" as const, label: "Operators", icon: <Users aria-hidden="true" /> }]
      : []),
    ...(canManageDevices
      ? [
          {
            value: "tokens" as const,
            label: "Enrolment tokens",
            icon: <KeyRound aria-hidden="true" />,
          },
        ]
      : []),
  ];

  return (
    <>
      <PageHeader
        index="03 / Configure"
        title="Administration"
        description="Operator accounts and one-time enrolment tokens for new gaming PCs. Account and token changes are recorded in the audit trail."
      />

      {!canManageUsers && !canManageDevices ? (
        <PermissionDenied permission="manage_users or manage_devices" />
      ) : (
        <div className="flex flex-col gap-5">
          {items.length > 1 && (
            <GlassTabBar
              aria-label="Administration sections"
              items={items}
              value={section}
              onValueChange={setSection}
              className="self-start"
              style={{ width: items.length * 150 + 16 }}
            />
          )}
          {canManageUsers && section === "accounts" && <AccountsCard />}
          {canManageDevices && section === "tokens" && <TokensCard />}
        </div>
      )}
    </>
  );
}

function AccountsCard() {
  const { session } = useAuth();
  const users = useQuery({ queryKey: queryKeys.users, queryFn: api.users });
  const [creating, setCreating] = useState(false);
  const [deactivating, setDeactivating] = useState<UserSummary | null>(null);

  return (
    <Card>
      <CardHeader
        title="Operator accounts"
        description="Accounts that can sign in to this server. Deactivation signs the operator out on every device immediately."
        actions={
          <GlassButton
            size="sm"
            material="tinted"
            className="bg-accent font-semibold text-accent-text"
            onClick={() => setCreating(true)}
          >
            <Plus className="size-3.5" aria-hidden="true" />
            New operator
          </GlassButton>
        }
      />
      {users.isPending ? (
        <div className="p-5">
          <LoadingState label="Loading operators" />
        </div>
      ) : users.error !== null && users.error !== undefined ? (
        <div className="p-5">
          <ErrorState error={users.error} onRetry={() => void users.refetch()} />
        </div>
      ) : users.data.users.length === 0 ? (
        <div className="p-5">
          <EmptyState
            title="No operators"
            description="Create an account so someone can sign in to the venue console."
          />
        </div>
      ) : (
        <Table>
          <Thead>
            <tr>
              <Th>Operator</Th>
              <Th className="w-28">Role</Th>
              <Th className="w-32">Status</Th>
              <Th>Last sign-in</Th>
              <Th>Created</Th>
              <Th className="w-32">
                <span className="sr-only">Actions</span>
              </Th>
            </tr>
          </Thead>
          <Tbody>
            {users.data.users.map((user) => (
              <Tr key={user.id}>
                <Td>
                  <span className="block text-sm font-medium text-text">{user.display_name}</span>
                  <span className="mt-0.5 block text-[11px] text-muted">{user.email}</span>
                </Td>
                <Td>
                  <Badge tone={ROLE_TONE[user.role]}>{humanise(user.role)}</Badge>
                </Td>
                <Td>
                  <Badge tone={user.is_active ? "success" : "neutral"} dot>
                    {user.is_active ? "Active" : "Deactivated"}
                  </Badge>
                </Td>
                <Td>
                  <span className="text-xs text-muted">
                    {user.last_login_at === null ? "Never" : formatDateTime(user.last_login_at)}
                  </span>
                </Td>
                <Td>
                  <span className="text-xs text-muted">{formatDate(user.created_at)}</span>
                </Td>
                <Td>
                  {!user.is_active ? (
                    <span className="text-xs text-muted">—</span>
                  ) : user.id === session?.user.id ? (
                    <span className="text-xs text-muted">Current account</span>
                  ) : (
                    <Button
                      variant="ghost"
                      size="sm"
                      className="text-critical hover:bg-critical-soft"
                      onClick={() => setDeactivating(user)}
                    >
                      Deactivate
                    </Button>
                  )}
                </Td>
              </Tr>
            ))}
          </Tbody>
        </Table>
      )}

      {creating && <CreateUserDialog onOpenChange={(open) => setCreating(open)} />}
      {deactivating !== null && (
        <DeactivateUserDialog
          user={deactivating}
          onOpenChange={(open) => {
            if (!open) setDeactivating(null);
          }}
        />
      )}
    </Card>
  );
}

function TokensCard() {
  const tokens = useQuery({
    queryKey: queryKeys.enrollmentTokens,
    queryFn: api.enrollmentTokens,
  });
  const [creating, setCreating] = useState(false);
  const [created, setCreated] = useState<CreatedEnrollmentToken | null>(null);

  return (
    <Card>
      <CardHeader
        title="Enrolment tokens"
        description="Each token lets one new gaming PC register once. The secret is shown only at creation and cannot be retrieved later. The 200 most recent tokens are listed."
        actions={
          <GlassButton
            size="sm"
            material="tinted"
            className="bg-accent font-semibold text-accent-text"
            onClick={() => setCreating(true)}
          >
            <Plus className="size-3.5" aria-hidden="true" />
            New token
          </GlassButton>
        }
      />
      {tokens.isPending ? (
        <div className="p-5">
          <LoadingState label="Loading enrolment tokens" />
        </div>
      ) : tokens.error !== null && tokens.error !== undefined ? (
        <div className="p-5">
          <ErrorState error={tokens.error} onRetry={() => void tokens.refetch()} />
        </div>
      ) : tokens.data.tokens.length === 0 ? (
        <div className="p-5">
          <EmptyState
            title="No enrolment tokens yet"
            description="Create a token when a new gaming PC is ready to enrol; it can be used once before it expires."
          />
        </div>
      ) : (
        <Table>
          <Thead>
            <tr>
              <Th>Label</Th>
              <Th className="w-32">State</Th>
              <Th>Created</Th>
              <Th>Expires</Th>
              <Th>Used</Th>
            </tr>
          </Thead>
          <Tbody>
            {tokens.data.tokens.map((token) => (
              <Tr key={token.id}>
                <Td>
                  <span className="text-sm font-medium text-text">{token.label}</span>
                </Td>
                <Td>
                  <Badge tone={TOKEN_TONE[token.state]} dot>
                    {humanise(token.state)}
                  </Badge>
                </Td>
                <Td>
                  <span className="text-xs text-muted">{formatDateTime(token.created_at)}</span>
                </Td>
                <Td>
                  <span className="text-xs text-muted">{formatDateTime(token.expires_at)}</span>
                </Td>
                <Td>
                  <span className="text-xs text-muted">
                    {token.used_at === null ? "—" : formatDateTime(token.used_at)}
                  </span>
                </Td>
              </Tr>
            ))}
          </Tbody>
        </Table>
      )}

      {creating && (
        <CreateTokenDialog
          onOpenChange={(open) => {
            if (!open) setCreating(false);
          }}
          onCreated={(token) => setCreated(token)}
        />
      )}
      {created !== null && (
        <TokenRevealDialog created={created} onClose={() => setCreated(null)} />
      )}
    </Card>
  );
}
