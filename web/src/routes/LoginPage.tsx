import {
  Eye,
  EyeOff,
  KeyRound,
  LayoutDashboard,
  Monitor,
  Server,
  ShieldCheck,
} from "lucide-react";
import { useState } from "react";
import type { FormEvent } from "react";
import { Navigate, useLocation, useNavigate } from "react-router";
import { Glass } from "glisse";

import { useAuth } from "../app/auth";
import { ApiRequestError } from "../lib/api/client";
import { BrandMark } from "../components/Brand";
import { GlassBackdrop } from "../components/GlassBackdrop";
import { LoginFloorMap } from "../components/LoginFloorMap";
import { GlassActionButton } from "../components/liquid-glass/glass-action-button";
import { GlassInput } from "../components/liquid-glass/glass-input";
import { Field } from "../components/ui/field";
import { Input } from "../components/ui/input";

/** Only a path on this origin is accepted as a post-login destination. */
function safeDestination(value: unknown): string {
  return typeof value === "string" && value.startsWith("/") && !value.startsWith("//")
    ? value
    : "/";
}

const PIPELINE = [
  {
    icon: Monitor,
    title: "Gaming PCs",
    copy: "The agent reports every mouse, keyboard and headset.",
  },
  {
    icon: Server,
    title: "Venue server",
    copy: "Rules verify, attribute and record each change.",
  },
  {
    icon: LayoutDashboard,
    title: "Operator desk",
    copy: "Alerts, sessions and the audit trail on one screen.",
  },
];

const LEGEND = [
  { label: "Online", dot: "bg-success" },
  { label: "In session", dot: "bg-accent" },
  { label: "Alert", dot: "bg-warning" },
  { label: "Offline", dot: "bg-border-strong" },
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
  // While the sign-in sweep is running the operator already has a session,
  // but the login page has to stay on screen until the wave turns it.
  const [transitioning, setTransitioning] = useState(false);

  const destination = safeDestination(
    (location.state as { from?: unknown } | null)?.from,
  );

  if (session !== null && !transitioning) {
    return <Navigate to={destination} replace />;
  }

  function onSubmit(event: FormEvent<HTMLFormElement>) {
    // GlassActionButton is the form's submit button; its onAction does the work.
    event.preventDefault();
  }

  async function signIn() {
    if (submitting) return;
    setError(null);
    setSubmitting(true);
    setTransitioning(true);
    try {
      await login(email.trim(), password);
    } catch (failure) {
      setTransitioning(false);
      setSubmitting(false);
      setError(
        failure instanceof ApiRequestError
          ? failure.retryAfterSeconds === null
            ? failure.message
            : `${failure.message} Try again in ${failure.retryAfterSeconds} seconds.`
          : "The sign-in could not be completed.",
      );
      throw failure;
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <main className="relative isolate min-h-screen text-text">
      <GlassBackdrop />
      <div className="relative z-10 mx-auto grid min-h-screen w-full max-w-[1360px] lg:grid-cols-[minmax(0,1fr)_460px]">
        <section className="flex flex-col justify-between gap-10 px-6 py-8 sm:px-10 lg:px-14 lg:py-10 xl:px-20">
          <div className="reveal flex items-center gap-3">
            <BrandMark className="size-10" />
            <div>
              <p className="type-title text-[19px] leading-none text-text">KRIDA</p>
              <p className="mt-1.5 text-[11px] font-medium leading-none text-muted">
                Venue operations
              </p>
            </div>
          </div>

          <div className="max-w-[740px]">
            <h1 className="reveal reveal-delay-1 type-display text-balance text-[clamp(2.65rem,5vw,4.15rem)] text-text">
              Know what left the room before the customer does.
            </h1>
            <p className="reveal reveal-delay-2 mt-6 max-w-[52ch] text-[15px] leading-relaxed text-muted">
              KRIDA turns peripheral removals across your gaming floor into attributed,
              auditable alerts. Alerts, inventory and the audit trail stay on your LAN - no cloud
              account, no subscription, no data leaving the building.
            </p>

            <div className="reveal reveal-delay-3 mt-9 hidden max-w-[680px] sm:block">
              <Glass className="overflow-hidden rounded-2xl">
                <div className="flex items-center justify-between gap-3 border-b border-border/60 px-4 py-2.5">
                  <p className="type-title text-[13px] text-text">Venue signal path</p>
                  <span className="inline-flex items-center gap-1.5 rounded-full border border-success/30 bg-success-soft px-2 py-0.5 text-[11px] font-semibold text-success">
                    <span
                      className="status-dot-online size-1.5 rounded-full bg-success"
                      aria-hidden="true"
                    />
                    LAN only
                  </span>
                </div>

                <div className="px-3 pt-3">
                  <LoginFloorMap />
                </div>

                <div className="flex flex-wrap items-center gap-x-4 gap-y-1.5 px-4 pb-3 text-[11px] text-muted">
                  {LEGEND.map((entry) => (
                    <span key={entry.label} className="inline-flex items-center gap-1.5">
                      <span
                        className={`size-1.5 rounded-full ${entry.dot}`}
                        aria-hidden="true"
                      />
                      {entry.label}
                    </span>
                  ))}
                </div>

                <div className="grid border-t border-border/60 sm:grid-cols-3 sm:divide-x sm:divide-border/60">
                  {PIPELINE.map((step) => {
                    const Icon = step.icon;
                    return (
                      <div key={step.title} className="flex items-start gap-2.5 px-4 py-3.5">
                        <span
                          className="grid size-7 shrink-0 place-items-center rounded-md border border-border/60 bg-bg/40 text-accent"
                          aria-hidden="true"
                        >
                          <Icon className="size-3.5" />
                        </span>
                        <div className="min-w-0">
                          <p className="text-[12.5px] font-semibold text-text">{step.title}</p>
                          <p className="mt-0.5 text-[11.5px] leading-snug text-muted">
                            {step.copy}
                          </p>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </Glass>
            </div>
          </div>

          <p className="reveal reveal-delay-4 hidden text-xs text-muted lg:block">
            Authorised operators only. Sessions expire, and every action is logged.
          </p>
        </section>

        <section className="reveal-right flex items-center px-6 py-10 lg:px-10 lg:py-12">
          <Glass className="reveal reveal-delay-2 mx-auto w-full max-w-[400px] rounded-3xl px-7 py-8 sm:px-8">
            <div className="w-full">
              <div className="reveal reveal-delay-2 mb-7">
                <span
                  className="mb-5 grid size-10 place-items-center rounded-[10px] border border-accent/25 bg-accent-soft text-accent"
                  aria-hidden="true"
                >
                  <KeyRound className="size-4" />
                </span>
                <h2 className="type-title text-[26px] text-text">Operator sign-in</h2>
                <p className="mt-1.5 text-[13px] leading-relaxed text-muted">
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
                            className="grid size-6 place-items-center rounded-full text-muted transition-colors hover:bg-surface-2 hover:text-text focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus"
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

                <div className="reveal reveal-delay-3 mt-6">
                  <GlassActionButton
                    type="submit"
                    size="lg"
                    material="tinted"
                    className="krida-login-action bg-accent font-semibold text-accent-text"
                    pendingLabel="Signing in"
                    successLabel="Signed in"
                    errorLabel="Try again"
                    resetKey={`${email}|${password}`}
                    onAction={signIn}
                    sweep={{
                      change: () => navigate(destination, { replace: true }),
                      from: "center",
                      colors: ["#062a5c", "#0b5fd0", "#57c7ff", "#e8f6ff"],
                    }}
                  >
                    Sign in
                  </GlassActionButton>
                </div>
              </form>

              <div className="reveal reveal-delay-4 mt-7 flex items-start gap-2.5 rounded-xl border border-border/60 bg-bg/35 px-3.5 py-3">
                <ShieldCheck className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
                <p className="text-xs leading-relaxed text-muted">
                  The session is kept in a secure, HTTP-only cookie. This browser never stores your
                  password.
                </p>
              </div>
            </div>
          </Glass>
        </section>
      </div>
    </main>
  );
}
