import {
  Eye,
  EyeOff,
  KeyRound,
  LoaderCircle,
  MonitorSmartphone,
  ScanLine,
  ShieldCheck,
  WifiOff,
} from "lucide-react";
import { useState } from "react";
import type { FormEvent } from "react";
import { Navigate, useLocation, useNavigate } from "react-router";

import { useAuth } from "../app/auth";
import { ApiRequestError } from "../lib/api/client";
import { Button } from "../components/ui/button";
import { Field } from "../components/ui/field";
import { Input } from "../components/ui/input";

/** Only a path on this origin is accepted as a post-login destination. */
function safeDestination(value: unknown): string {
  return typeof value === "string" && value.startsWith("/") && !value.startsWith("//")
    ? value
    : "/";
}

const HIGHLIGHTS = [
  {
    icon: ScanLine,
    title: "Peripheral removal in seconds",
    copy: "Every gaming PC reports its mouse, keyboard and headset over your own LAN.",
  },
  {
    icon: MonitorSmartphone,
    title: "One desk for the whole floor",
    copy: "Fleet status, alerts, rentals and the asset register in one live console.",
  },
  {
    icon: WifiOff,
    title: "No cloud, no telemetry",
    copy: "Sessions, audit history and encryption keys never leave the building.",
  },
];

/** The sign-in screen. */
export function LoginPage() {
  const { session, login } = useAuth();
  const location = useLocation();
  const navigate = useNavigate();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  const destination = safeDestination(
    (location.state as { from?: unknown } | null)?.from,
  );

  if (session !== null) {
    return <Navigate to={destination} replace />;
  }

  async function onSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (submitting) return;
    setError(null);
    setSubmitting(true);
    try {
      await login(email.trim(), password);
      await navigate(destination, { replace: true });
    } catch (failure) {
      if (failure instanceof ApiRequestError) {
        setError(
          failure.retryAfterSeconds === null
            ? failure.message
            : `${failure.message} Try again in ${failure.retryAfterSeconds} seconds.`,
        );
      } else {
        setError("The sign-in could not be completed.");
      }
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <main className="relative flex min-h-screen flex-col overflow-hidden bg-bg text-text lg:flex-row">
      <div className="aurora-backdrop pointer-events-none absolute inset-0" aria-hidden="true" />
      <div
        className="grid-backdrop pointer-events-none absolute inset-x-0 top-0 h-[32rem] opacity-60"
        aria-hidden="true"
      />

      <section className="relative flex flex-1 flex-col justify-between gap-12 px-6 py-10 lg:px-14 lg:py-14">
        <div className="flex items-center gap-3">
          <span className="grid size-11 place-items-center rounded-xl border border-accent/35 bg-gradient-to-br from-accent-soft to-surface text-accent shadow-[inset_0_1px_0_0_rgba(255,255,255,0.08)]">
            <ShieldCheck className="size-6" aria-hidden="true" />
          </span>
          <div>
            <p className="text-lg font-bold leading-none tracking-[0.22em]">KRIDA</p>
            <p className="mt-1.5 text-[10px] font-bold uppercase tracking-[0.28em] text-muted">
              Venue console
            </p>
          </div>
        </div>

        <div className="max-w-xl">
          <div className="mb-5 inline-flex items-center gap-2 rounded-full border border-border bg-surface/70 px-3 py-1 text-[10px] font-bold uppercase tracking-[0.14em] text-muted backdrop-blur">
            <span className="size-1.5 rounded-full bg-accent" aria-hidden="true" />
            LAN-first · On-premises monitoring
          </div>
          <h1 className="text-3xl font-semibold leading-[1.12] tracking-[-0.04em] lg:text-[44px]">
            Know what left the room
            <span className="block text-accent">before the customer does.</span>
          </h1>
          <p className="mt-5 max-w-lg text-sm leading-relaxed text-muted">
            KRIDA turns peripheral removals across your gaming floor into attributed,
            auditable alerts. Alerts, inventory and the audit trail stay on your LAN —
            no cloud account, no subscription, no data leaving the building.
          </p>

          <div className="mt-8 grid gap-3">
            {HIGHLIGHTS.map((item) => {
              const Icon = item.icon;
              return (
                <div
                  key={item.title}
                  className="flex items-start gap-3 rounded-xl border border-border/80 bg-surface/55 px-4 py-3 backdrop-blur-sm"
                >
                  <span className="mt-0.5 grid size-8 shrink-0 place-items-center rounded-lg border border-border bg-surface-2/80 text-accent">
                    <Icon className="size-4" aria-hidden="true" />
                  </span>
                  <div>
                    <p className="text-[13px] font-semibold text-text">{item.title}</p>
                    <p className="mt-0.5 text-xs leading-relaxed text-muted">{item.copy}</p>
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        <p className="text-[11px] text-muted">
          Authorised operators only. Sessions expire, and every action is logged.
        </p>
      </section>

      <section className="relative flex w-full items-center justify-center px-4 py-10 lg:w-[31rem] lg:px-8">
        <div className="w-full max-w-sm rounded-2xl border border-border-strong/50 bg-surface/90 p-7 shadow-[0_32px_80px_-32px_rgba(0,0,0,0.85),inset_0_1px_0_0_color-mix(in_srgb,white_4%,transparent)] backdrop-blur-xl">
          <div className="mb-6 flex items-center gap-3">
            <span className="grid size-9 place-items-center rounded-lg border border-accent/30 bg-accent-soft text-accent">
              <KeyRound className="size-4" aria-hidden="true" />
            </span>
            <div>
              <h2 className="text-sm font-semibold uppercase tracking-[0.12em] text-text">
                Operator sign-in
              </h2>
              <p className="mt-0.5 text-[11px] text-muted">Venue server · HTTPS session</p>
            </div>
          </div>

          <form
            onSubmit={(event) => {
              void onSubmit(event);
            }}
            noValidate
          >
            <div className="space-y-4">
              <Field label="Email">
                {({ id, describedBy }) => (
                  <Input
                    id={id}
                    aria-describedby={describedBy}
                    type="email"
                    name="email"
                    autoComplete="username"
                    inputMode="email"
                    required
                    autoFocus
                    value={email}
                    onChange={(event) => setEmail(event.target.value)}
                    placeholder="operator@venue.local"
                  />
                )}
              </Field>

              <Field label="Password" error={error}>
                {({ id, describedBy }) => (
                  <div className="relative">
                    <Input
                      id={id}
                      aria-describedby={describedBy}
                      type={showPassword ? "text" : "password"}
                      name="password"
                      autoComplete="current-password"
                      required
                      invalid={error !== null}
                      value={password}
                      onChange={(event) => setPassword(event.target.value)}
                      className="pr-10"
                      placeholder="Enter your password"
                    />
                    <button
                      type="button"
                      onClick={() => setShowPassword((current) => !current)}
                      aria-label={showPassword ? "Hide password" : "Show password"}
                      aria-pressed={showPassword}
                      className="absolute right-1.5 top-1/2 grid size-7 -translate-y-1/2 place-items-center rounded-md text-muted transition-colors hover:bg-surface-2 hover:text-text focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                    >
                      {showPassword ? (
                        <EyeOff className="size-4" aria-hidden="true" />
                      ) : (
                        <Eye className="size-4" aria-hidden="true" />
                      )}
                    </button>
                  </div>
                )}
              </Field>
            </div>

            <Button type="submit" className="mt-6 w-full" disabled={submitting}>
              {submitting ? (
                <>
                  <LoaderCircle className="size-4 animate-spin" aria-hidden="true" />
                  Signing in
                </>
              ) : (
                "Sign in"
              )}
            </Button>
          </form>

          <div className="mt-5 flex items-start gap-2 border-t border-border/70 pt-4">
            <ShieldCheck className="mt-0.5 size-3.5 shrink-0 text-success" aria-hidden="true" />
            <p className="text-[11px] leading-relaxed text-muted">
              The session is kept in a secure, HTTP-only cookie. This browser never stores
              your password.
            </p>
          </div>
        </div>
      </section>
    </main>
  );
}
