import { KeyRound, LoaderCircle, ShieldCheck } from "lucide-react";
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

/** The sign-in screen. */
export function LoginPage() {
  const { session, login } = useAuth();
  const location = useLocation();
  const navigate = useNavigate();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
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
    <div className="relative flex min-h-screen flex-col bg-bg text-text lg:flex-row">
      <div className="grid-backdrop pointer-events-none absolute inset-x-0 top-0 h-64 opacity-70" aria-hidden="true" />

      <section className="relative flex flex-1 flex-col justify-between px-6 py-10 lg:px-14 lg:py-14">
        <div className="flex items-center gap-3">
          <span className="grid size-11 place-items-center rounded-xl border border-accent/40 bg-accent-soft text-accent">
            <ShieldCheck className="size-6" aria-hidden="true" />
          </span>
          <div>
            <p className="text-lg font-bold tracking-[0.22em]">KRIDA</p>
            <p className="text-[10px] uppercase tracking-[0.3em] text-muted">Venue console</p>
          </div>
        </div>

        <div className="my-12 max-w-lg">
          <h1 className="text-3xl font-semibold leading-tight tracking-tight lg:text-4xl">
            Know what left the room
            <span className="text-accent"> before the customer does.</span>
          </h1>
          <p className="mt-4 text-sm leading-relaxed text-muted">
            Every gaming PC reports its peripherals to this venue server. Alerts, inventory and
            the audit trail stay on your LAN — no cloud account, no subscription, no data
            leaving the building.
          </p>
          <ul className="mt-8 space-y-2 text-xs text-muted">
            <li className="flex items-center gap-2">
              <span className="size-1.5 rounded-full bg-accent" aria-hidden="true" />
              Peripheral removal detected in seconds
            </li>
            <li className="flex items-center gap-2">
              <span className="size-1.5 rounded-full bg-accent" aria-hidden="true" />
              Every acknowledgement recorded against an operator
            </li>
            <li className="flex items-center gap-2">
              <span className="size-1.5 rounded-full bg-accent" aria-hidden="true" />
              Works with the network you already have
            </li>
          </ul>
        </div>

        <p className="text-[11px] text-muted">
          Authorised operators only. Sessions expire, and every action is logged.
        </p>
      </section>

      <section className="relative flex w-full items-center justify-center border-t border-border bg-surface/70 px-6 py-10 lg:w-[28rem] lg:border-l lg:border-t-0">
        <form
          onSubmit={(event) => {
            void onSubmit(event);
          }}
          className="w-full max-w-sm"
          noValidate
        >
          <div className="mb-6 flex items-center gap-2 text-accent">
            <KeyRound className="size-4" aria-hidden="true" />
            <h2 className="text-sm font-semibold uppercase tracking-widest text-text">
              Operator sign-in
            </h2>
          </div>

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
                <Input
                  id={id}
                  aria-describedby={describedBy}
                  type="password"
                  name="password"
                  autoComplete="current-password"
                  required
                  invalid={error !== null}
                  value={password}
                  onChange={(event) => setPassword(event.target.value)}
                  placeholder="••••••••••••"
                />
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

          <p className="mt-4 text-[11px] leading-relaxed text-muted">
            The session is kept in a secure, HTTP-only cookie. This browser never stores your
            password.
          </p>
        </form>
      </section>
    </div>
  );
}
