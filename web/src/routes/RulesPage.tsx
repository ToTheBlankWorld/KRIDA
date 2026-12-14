import { useQuery } from "@tanstack/react-query";
import { SlidersHorizontal } from "lucide-react";

import { PageHeader } from "../components/PageHeader";
import { Badge } from "../components/ui/badge";
import { EmptyState, ErrorState, LoadingState } from "../components/ui/states";
import { Table, Tbody, Td, Th, Thead, Tr } from "../components/ui/table";
import { queryKeys } from "../app/query";
import { api } from "../lib/api/client";
import { formatSeconds } from "../lib/format";

/**
 * The rule set the alert engine is running.
 *
 * Read-only in this stage: the values here are the ones the engine actually
 * uses, so an operator can see why an alert was critical without opening the
 * database. Editing them is a settings-screen concern and arrives with it.
 */
export function RulesPage() {
  const rules = useQuery({ queryKey: queryKeys.rules, queryFn: api.alertRules });

  return (
    <>
      <PageHeader
        title="Alert rules"
        description="How each alert kind behaves: its severity, how long a condition must hold, and how long the engine stays quiet after raising one."
      />

      {rules.isPending ? (
        <LoadingState label="Loading rules" />
      ) : rules.error !== null && rules.error !== undefined ? (
        <ErrorState error={rules.error} onRetry={() => void rules.refetch()} />
      ) : rules.data.rules.length === 0 ? (
        <EmptyState
          icon={<SlidersHorizontal className="size-6" />}
          title="No rules configured"
          description="The server seeds its default rules on first start; an empty table means the migration has not run."
        />
      ) : (
        <div className="overflow-hidden rounded-lg border border-border bg-surface">
          <Table>
            <Thead>
              <tr>
                <Th>Alert</Th>
                <Th className="w-28">Severity</Th>
                <Th className="w-32">Verification</Th>
                <Th className="w-28">Cooldown</Th>
                <Th className="w-28">Enabled</Th>
              </tr>
            </Thead>
            <Tbody>
              {rules.data.rules.map((rule) => (
                <Tr key={rule.kind}>
                  <Td>
                    <span className="block text-sm text-text">{rule.title ?? rule.kind}</span>
                    <span className="numeric mt-0.5 block text-[11px] text-muted">{rule.kind}</span>
                  </Td>
                  <Td>
                    <span className="flex flex-col gap-1">
                      <Badge
                        tone={
                          rule.severity === "critical"
                            ? "critical"
                            : rule.severity === "warning"
                              ? "warning"
                              : "info"
                        }
                      >
                        {rule.severity}
                      </Badge>
                      {rule.default_severity !== null &&
                        rule.default_severity !== rule.severity && (
                          <span className="text-[10px] text-muted">
                            default {rule.default_severity}
                          </span>
                        )}
                    </span>
                  </Td>
                  <Td>
                    <span className="numeric text-xs text-text">
                      {formatSeconds(rule.verification_secs)}
                    </span>
                  </Td>
                  <Td>
                    <span className="numeric text-xs text-text">
                      {formatSeconds(rule.cooldown_secs)}
                    </span>
                  </Td>
                  <Td>
                    <Badge tone={rule.enabled ? "success" : "neutral"} dot>
                      {rule.enabled ? "on" : "off"}
                    </Badge>
                  </Td>
                </Tr>
              ))}
            </Tbody>
          </Table>
        </div>
      )}
    </>
  );
}
