import {
  Activity,
  Eye,
  EyeOff,
  KeyRound,
  Monitor,
  Radio,
  Server,
  ShieldCheck,
} from "lucide-react";
import { useState } from "react";
import type { FormEvent } from "react";
import { Navigate, useLocation, useNavigate } from "react-router";

import { useAuth } from "../app/auth";
import { ApiRequestError } from "../lib/api/client";
import { BrandLockup, BrandMark } from "../components/Brand";
import { AsciiFieldBackground } from "../components/background/AsciiFieldBackground";
import { GlassActionButton } from "../components/liquid-glass/glass-action-button";
import { GlassCard } from "../components/liquid-glass/glass-card";
import { GlassInput } from "../components/liquid-glass/glass-input";
import { Field } from "../components/ui/field";
import { Input } from "../components/ui/input";

/** Only a path on this origin is accepted as a post-login destination. */
function safeDestination(value: unknown): string {
  return typeof value === "string" && value.startsWith("/") && !value.startsWith("//")
    ? value
    : "/";
}

const STEPS = [
  { n: "01", icon: Monitor, title: "Detect", copy: "Every mouse, keyboard and headset reports its hardware identity." },
  { n: "02", icon: Radio, title: "Verify", copy: "Rules wait out reseats and correlate the events around each removal." },
  { n: "03", icon: Server, title: "Attribute", copy: "The venue server ties the change to a PC, a customer and a clock." },
  { n: "04", icon: Activity, title: "Audit", copy: "Operators resolve with a reason; the trail keeps it." },
];

const TICKER = [
  "Peripheral removed",
  "Reseat within window",
  "Unknown USB",
  "Agent silent",
  "Session ended",
  "Alert resolved",
  "Audit written",
];

/** The sign-in screen: the front door of the venue console. */
export function LoginPage() {
  const { session, login } = useAuth();
  const location = useLocation();
  const navigate = useNavigate();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // While the sign-in sweep runs the operator already has a session, but the
  // login page stays on screen until the wave turns it.
  const [transitioning, setTransitioning] = useState(false);

  const destination = safeDestination((location.state as { from?: unknown } | null)?.from);

  if (session !== null && !transitioning) {
    return <Navigate to={destination} replace />;
  }

  async function signIn() {
    if (email.trim() === "" || password === "") {
      const message = "Enter your email and password to continue.";
      setError(message);
      throw new Error(message);
    }
    setError(null);
    setTransitioning(true);
    try {
      await login(email.trim(), password);
    } catch (failure) {
      setTransitioning(false);
      const message =
        failure instanceof ApiRequestError
          ? failure.retryAfterSeconds === null
            ? failure.message
            : `${failure.message} Try again in ${failure.retryAfterSeconds} seconds.`
          : "The sign-in could not be completed.";
      setError(message);
      throw failure;
    }
  }

  return (
    <main className="grid min-h-screen bg-bg text-text lg:grid-cols-[minmax(0,1.12fr)_minmax(440px,0.88fr)]">
      {/* Marquee stage: desktop only, so the form is the first thing on a phone. */}
      <section className="login-stage hidden min-h-screen flex-col justify-between gap-8 p-10 lg:flex xl:p-14">
        <AsciiFieldBackground
          theme="auto"
          accentColor="blue"
          position="absolute"
          cellSize={10}
          hoverReach={172}
          quietCenter
          quietCenterStrength={0.38}
          opacity={1.18}
          speed={0.85}
          className="login-ascii-field bg-bg"
        />
        <div className="relative z-10 flex items-center justify-between gap-4">
          <BrandLockup />
          <span className="krida-tag border-border-strong bg-bg text-muted">
            <span className="size-1.5 rounded-[1px] bg-success" aria-hidden="true" />
            LAN only / venue console
          </span>
        </div>

        <div className="relative z-10">
          <p className="mb-5 flex items-center gap-2 font-mono text-[10.5px] font-semibold uppercase tracking-[0.18em] text-muted">
            <span className="h-px w-8 bg-highlight" aria-hidden="true" />
            Front desk · entry 01
          </p>
          <h1 className="type-display text-[clamp(3.4rem,6.7vw,7rem)] leading-[0.86] text-text">
            Every cable
            <br />
            <span className="text-accent">accounted</span>
            <br />
            for.
          </h1>
          <p className="mt-7 max-w-[48ch] text-[15px] leading-relaxed text-muted">
            KRIDA turns peripheral removals across your gaming floor into attributed,
            auditable alerts. Alerts, inventory and the audit trail stay on your LAN — no
            cloud account, no subscription, no data leaving the building.
          </p>
        </div>

        <div className="relative z-10">
          <div className="login-ticker mb-5 rounded-[4px]" aria-hidden="true">
            {[0, 1].map((copy) => (
              <div key={copy} className="login-ticker-track">
                {TICKER.map((item) => (
                  <span
                    key={`${copy}-${item}`}
                    className="flex items-center gap-2 font-mono text-[10px] font-semibold uppercase tracking-[0.12em] text-muted"
                  >
                    <span className="size-1.5 bg-highlight" />
                    {item}
                  </span>
                ))}
              </div>
            ))}
          </div>

          <ol className="grid grid-cols-4 border border-border-strong bg-bg">
            {STEPS.map((step, index) => {
              const Icon = step.icon;
              return (
                <li
                  key={step.n}
                  className={
                    index < STEPS.length - 1
                      ? "border-r border-border px-4 py-4"
                      : "px-4 py-4"
                  }
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-mono text-[10px] font-semibold tracking-[0.1em] text-accent">
                      {step.n}
                    </span>
                    <Icon className="size-4 text-muted" aria-hidden="true" />
                  </div>
                  <p className="type-title mt-3 text-[20px] leading-none text-text">{step.title}</p>
                  <p className="mt-1.5 text-[11px] leading-snug text-muted">{step.copy}</p>
                </li>
              );
            })}
          </ol>
        </div>
      </section>

      {/* Sign-in door */}
      <section className="relative flex min-h-screen flex-col justify-center px-5 py-8 sm:px-10 lg:border-l lg:border-border lg:px-12 xl:px-20">
        <h1 className="sr-only lg:hidden">KRIDA venue console — front desk access</h1>
        <div className="mb-8 flex items-center justify-between gap-4 lg:hidden">
          <BrandLockup compact />
          <span className="krida-tag border-border-strong bg-surface text-muted">
            <span className="size-1.5 rounded-[1px] bg-success" aria-hidden="true" />
            LAN only
          </span>
        </div>

        <GlassCard
          material="clear"
          className="login-panel reveal relative mx-auto w-full max-w-[460px] overflow-hidden rounded-[12px]"
        >
          <div className="login-rule" aria-hidden="true" />
          <div className="px-6 py-7 sm:px-8 sm:py-9">
            <div className="mb-7 flex items-start justify-between gap-4">
              <div>
                <p className="font-mono text-[10px] font-semibold uppercase tracking-[0.16em] text-muted">
                  Operator access
                </p>
                <h2 className="type-display mt-2 text-[38px] leading-[0.92] text-text sm:text-[42px]">
                  Operator <span className="whitespace-nowrap">sign-in</span>
                </h2>
                <p className="mt-2.5 text-[13px] leading-relaxed text-muted">
                  Venue server over an HTTPS session.
                </p>
              </div>
              <span
                className="grid size-11 shrink-0 place-items-center rounded-[5px] border border-border-strong bg-bg text-accent"
                aria-hidden="true"
              >
                <KeyRound className="size-5" />
              </span>
            </div>

            <form
              onSubmit={(event: FormEvent<HTMLFormElement>) => event.preventDefault()}
              noValidate
            >
              <div className="flex flex-col gap-4">
                <Field label="Email">
                  {({ id, describedBy }) => (
                    <GlassInput
                      id={id}
                      aria-describedby={describedBy}
                      type="email"
                      name="email"
                      autoComplete="username"
                      inputMode="email"
                      required
                      autoFocus
                      size="md"
                      value={email}
                      onValueChange={setEmail}
                      placeholder="operator@venue.local"
                      clearLabel="Clear email"
                      className="w-full"
                      inputClassName="krida-glass-email !h-8 !rounded-full !px-2 !leading-8"
                    />
                  )}
                </Field>

                <Field label="Password" error={error}>
                  {({ id, describedBy }) => (
                    <Input
                      id={id}
                      aria-describedby={describedBy}
                      type={showPassword ? "text" : "password"}
                      name="password"
                      autoComplete="current-password"
                      required
                      size="lg"
                      invalid={error !== null}
                      value={password}
                      onChange={(event) => setPassword(event.target.value)}
                      placeholder="Enter your password"
                      trailing={
                        <button
                          type="button"
                          onClick={() => setShowPassword((current) => !current)}
                          aria-label={showPassword ? "Hide password" : "Show password"}
                          aria-pressed={showPassword}
                          className="grid size-9 place-items-center rounded-[4px] text-muted transition-colors hover:bg-surface-2 hover:text-text focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
                        >
                          {showPassword ? (
                            <EyeOff className="size-4" aria-hidden="true" />
                          ) : (
                            <Eye className="size-4" aria-hidden="true" />
                          )}
                        </button>
                      }
                    />
                  )}
                </Field>
              </div>

              <GlassActionButton
                type="submit"
                size="lg"
                material="tinted"
                className="krida-login-action mt-6 h-12 w-full justify-between bg-accent px-4 text-sm font-semibold text-accent-text"
                pendingLabel="Signing in"
                successLabel="Signed in"
                errorLabel="Try again"
                resetKey={`${email}|${password}`}
                onAction={signIn}
                sweep={{
                  change: () => {
                    setTransitioning(false);
                    void navigate(destination, { replace: true });
                  },
                  from: "center",
                  colors: ["#06101f", "#1d4ed8", "#3b82f6", "#93c5fd"],
                }}
              >
                Sign in
              </GlassActionButton>
            </form>

            <div className="mt-6 flex items-start gap-2.5 border-t border-border pt-5">
              <ShieldCheck className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
              <p className="text-xs leading-relaxed text-muted">
                The session is kept in a secure, HTTP-only cookie. This browser never stores
                your password.
              </p>
            </div>
          </div>
        </GlassCard>

        <div className="mx-auto mt-6 flex w-full max-w-[460px] flex-wrap items-center justify-between gap-2 font-mono text-[10px] uppercase tracking-[0.1em] text-muted">
          <span className="inline-flex items-center gap-2">
            <BrandMark className="size-4" />
            Authorised operators only
          </span>
          <span>Sessions expire · actions are logged</span>
        </div>
      </section>
    </main>
  );
}
