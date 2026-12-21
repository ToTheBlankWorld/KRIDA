import {
  Eye,
  EyeOff,
  KeyRound,
  LoaderCircle,
  ShieldCheck,
} from "lucide-react";
import { useState } from "react";
import type { FormEvent } from "react";
import { Navigate, useLocation, useNavigate } from "react-router";

import { useAuth } from "../app/auth";
import { ApiRequestError } from "../lib/api/client";
import { BrandMark } from "../components/Brand";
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
    index: "01",
    title: "Peripheral removal in seconds",
    copy: "Every gaming PC reports its mouse, keyboard and headset over your own LAN.",
  },
  {
    index: "02",
    title: "One desk for the whole floor",
    copy: "Fleet status, alerts, rentals and the asset register in one live console.",
  },
  {
    index: "03",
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
    <main className="relative min-h-screen overflow-hidden bg-bg text-text">
      <div className="aurora-backdrop pointer-events-none absolute inset-0" aria-hidden="true" />
      <div
        className="grid-backdrop pointer-events-none absolute inset-x-0 top-0 h-[36rem] opacity-80"
        aria-hidden="true"
      />
      <div className="relative mx-auto grid min-h-screen w-full max-w-[1560px] lg:grid-cols-[1.12fr_470px]">
        <section className="flex flex-col justify-between gap-8 px-6 py-7 lg:gap-12 lg:px-14 lg:py-11">
          <div className="flex items-center gap-3">
            <BrandMark className="size-12 rounded-2xl" />
            <div>
              <p className="text-lg font-extrabold leading-none tracking-[0.16em] text-text">
                KRIDA
              </p>
              <p className="mt-1.5 font-mono text-[10px] font-medium uppercase tracking-[0.22em] text-muted">
                Venue console
              </p>
            </div>
          </div>

          <div className="max-w-3xl">
            <div className="mb-6 inline-flex items-center gap-2 rounded-full border border-accent/25 bg-accent-soft/60 px-3.5 py-1.5 font-mono text-[10px] font-semibold uppercase tracking-[0.12em] text-accent backdrop-blur">
              <span className="relative flex size-2" aria-hidden="true">
                <span className="absolute inline-flex size-full animate-ping rounded-full bg-accent opacity-50" />
                <span className="relative inline-flex size-2 rounded-full bg-accent" />
              </span>
              LAN-first · On-premises monitoring
            </div>
            <h1 className="text-[2.5rem] font-extrabold leading-[1.02] tracking-[-0.05em] sm:text-[3.25rem] lg:text-[3.25rem] 2xl:text-[3.6rem]">
              Know what left the room
              <span className="text-gradient block">before the customer does.</span>
            </h1>
            <p className="mt-6 max-w-xl text-sm leading-relaxed text-muted">
              KRIDA turns peripheral removals across your gaming floor into attributed,
              auditable alerts. Alerts, inventory and the audit trail stay on your LAN —
              no cloud account, no subscription, no data leaving the building.
            </p>

            <div className="mt-9 hidden gap-3 sm:grid sm:grid-cols-3">
              {HIGHLIGHTS.map((item) => (
                <div
                  key={item.title}
                  className="group relative overflow-hidden rounded-2xl border border-border/80 bg-surface/55 px-4 py-4 backdrop-blur-md transition-colors hover:border-accent/35"
                >
                  <div
                    className="pointer-events-none absolute -right-8 -top-10 size-24 rounded-full bg-accent/10 blur-2xl"
                    aria-hidden="true"
                  />
                  <span className="relative grid size-9 place-items-center rounded-xl border border-accent/25 bg-accent-soft/70 font-mono text-[11px] font-bold text-accent">
                    {item.index}
                  </span>
                  <p className="relative mt-3 text-[13px] font-bold leading-snug text-text">
                    {item.title}
                  </p>
                  <p className="relative mt-1.5 text-xs leading-relaxed text-muted">
                    {item.copy}
                  </p>
                </div>
              ))}
            </div>
          </div>

          <p className="hidden font-mono text-[10px] uppercase tracking-[0.12em] text-muted lg:block">
            Authorised operators only. Sessions expire, and every action is logged.
          </p>
        </section>

        <section className="relative flex items-center justify-center px-4 pb-10 lg:px-8 lg:py-11 lg:pr-12">
          <div className="relative w-full max-w-[420px]">
            <div
              className="pointer-events-none absolute -inset-8 rounded-[2.5rem] bg-accent/10 blur-3xl"
              aria-hidden="true"
            />
            <div className="panel relative overflow-hidden rounded-[1.8rem] p-7 shadow-[0_40px_100px_-36px_rgba(0,0,0,0.9)] sm:p-8">
              <div
                className="pointer-events-none absolute inset-x-0 top-0 h-1 bg-gradient-to-r from-transparent via-accent to-transparent"
                aria-hidden="true"
              />
              <div className="mb-7 flex items-center gap-3">
                <span className="grid size-10 place-items-center rounded-xl border border-accent/30 bg-accent-soft text-accent">
                  <KeyRound className="size-4" aria-hidden="true" />
                </span>
                <div>
                  <h2 className="text-base font-bold tracking-[-0.01em] text-text">
                    Operator sign-in
                  </h2>
                  <p className="mt-0.5 font-mono text-[10px] uppercase tracking-[0.1em] text-muted">
                    Venue server · HTTPS session
                  </p>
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
                          className="absolute right-1.5 top-1/2 grid size-7 -translate-y-1/2 place-items-center rounded-lg text-muted transition-colors hover:bg-surface-2 hover:text-text focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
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

              <div className="mt-6 flex items-start gap-2.5 border-t border-border/70 pt-5">
                <ShieldCheck className="mt-0.5 size-3.5 shrink-0 text-success" aria-hidden="true" />
                <p className="text-[11px] leading-relaxed text-muted">
                  The session is kept in a secure, HTTP-only cookie. This browser never stores
                  your password.
                </p>
              </div>
            </div>
          </div>
        </section>
      </div>
    </main>
  );
}
