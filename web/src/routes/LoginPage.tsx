import { Eye, EyeOff, KeyRound, LoaderCircle, MonitorCheck, ShieldCheck, WifiOff } from "lucide-react";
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

const FACTS = [
  {
    icon: MonitorCheck,
    title: "Peripheral removal, attributed",
    copy: "Every gaming PC reports its mouse, keyboard and headset over your own LAN.",
  },
  {
    icon: KeyRound,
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
    <main className="relative min-h-screen bg-bg text-text">
      <div className="mx-auto grid min-h-screen w-full max-w-[1320px] border-border lg:grid-cols-[minmax(0,1fr)_460px] lg:border-x">
        <section className="flex flex-col justify-between gap-12 px-6 py-8 lg:px-16 lg:py-12">
          <div className="reveal flex items-center gap-3">
            <BrandMark className="size-10" />
            <div>
              <p className="text-[16px] font-bold leading-none tracking-[-0.01em] text-text">KRIDA</p>
              <p className="mt-1 text-xs text-muted">Venue console</p>
            </div>
          </div>

          <div className="max-w-[720px]">
            <h1 className="reveal reveal-delay-1 text-[2.4rem] font-semibold leading-[1.04] tracking-[-0.04em] sm:text-[2.9rem] lg:text-[3.15rem]">
              Know what left the room{" "}
              <span className="block text-accent">before the customer does.</span>
            </h1>
            <p className="reveal reveal-delay-2 mt-6 max-w-lg text-[15px] leading-relaxed text-muted">
              KRIDA turns peripheral removals across your gaming floor into attributed,
              auditable alerts. Alerts, inventory and the audit trail stay on your LAN -
              no cloud account, no subscription, no data leaving the building.
            </p>

            <ul className="stagger mt-10 hidden divide-y divide-border border-y border-border sm:block">
              {FACTS.map((fact) => {
                const Icon = fact.icon;
                return (
                  <li key={fact.title} className="flex items-start gap-4 py-4">
                    <span
                      className="mt-0.5 grid size-8 shrink-0 place-items-center rounded-md border border-border bg-surface text-accent"
                      aria-hidden="true"
                    >
                      <Icon className="size-4" />
                    </span>
                    <div className="min-w-0">
                      <p className="text-[14px] font-semibold text-text">{fact.title}</p>
                      <p className="mt-1 text-[13px] leading-relaxed text-muted">{fact.copy}</p>
                    </div>
                  </li>
                );
              })}
            </ul>
          </div>

          <p className="reveal reveal-delay-4 hidden text-xs text-muted lg:block">
            Authorised operators only. Sessions expire, and every action is logged.
          </p>
        </section>

        <section className="reveal-right flex items-center border-t border-border bg-surface px-6 py-10 lg:border-l lg:border-t-0 lg:px-10 lg:py-12">
          <div className="mx-auto w-full max-w-[360px]">
            <div className="reveal reveal-delay-2 mb-7">
              <span
                className="mb-5 grid size-10 place-items-center rounded-lg border border-accent/25 bg-accent-soft text-accent"
                aria-hidden="true"
              >
                <KeyRound className="size-4" />
              </span>
              <h2 className="text-lg font-semibold tracking-[-0.02em] text-text">
                Operator sign-in
              </h2>
              <p className="mt-1 text-[13px] leading-relaxed text-muted">
                Venue server over an HTTPS session.
              </p>
            </div>

            <form
              onSubmit={(event) => {
                void onSubmit(event);
              }}
              noValidate
            >
              <div className="stagger space-y-4">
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

              <Button
                type="submit"
                className="reveal reveal-delay-3 mt-6 h-11 w-full"
                disabled={submitting}
              >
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

            <div className="reveal reveal-delay-4 mt-7 flex items-start gap-2.5 border-t border-border pt-5">
              <ShieldCheck className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
              <p className="text-xs leading-relaxed text-muted">
                The session is kept in a secure, HTTP-only cookie. This browser never stores your
                password.
              </p>
            </div>
          </div>
        </section>
      </div>
    </main>
  );
}
