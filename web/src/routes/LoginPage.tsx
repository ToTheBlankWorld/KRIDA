import {
  Eye,
  EyeOff,
  KeyRound,
  LayoutDashboard,
  LoaderCircle,
  Monitor,
  Server,
  ShieldCheck,
} from "lucide-react";
import { useState } from "react";
import type { FormEvent } from "react";
import { Navigate, useLocation, useNavigate } from "react-router";

import { useAuth } from "../app/auth";
import { ApiRequestError } from "../lib/api/client";
import { BrandMark } from "../components/Brand";
import { LoginFloorMap } from "../components/LoginFloorMap";
import { Button } from "../components/ui/button";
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
      <div className="mx-auto grid min-h-screen w-full max-w-[1360px] lg:grid-cols-[minmax(0,1fr)_460px]">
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
              <div className="overflow-hidden rounded-xl border border-border bg-surface shadow-[0_18px_44px_-32px_rgba(0,0,0,0.7)]">
                <div className="flex items-center justify-between gap-3 border-b border-border px-4 py-2.5">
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

                <div className="grid border-t border-border sm:grid-cols-3 sm:divide-x sm:divide-border">
                  {PIPELINE.map((step) => {
                    const Icon = step.icon;
                    return (
                      <div key={step.title} className="flex items-start gap-2.5 px-4 py-3.5">
                        <span
                          className="grid size-7 shrink-0 place-items-center rounded-md border border-border bg-bg text-accent"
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
              </div>
            </div>
          </div>

          <p className="reveal reveal-delay-4 hidden text-xs text-muted lg:block">
            Authorised operators only. Sessions expire, and every action is logged.
          </p>
        </section>

        <section className="reveal-right flex items-center border-t border-border bg-surface px-6 py-10 lg:border-l lg:border-t-0 lg:px-10 lg:py-12">
          <div className="mx-auto w-full max-w-[360px]">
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
                className="reveal reveal-delay-3 mt-6 h-11 w-full text-sm"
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

            <div className="reveal reveal-delay-4 mt-7 flex items-start gap-2.5 rounded-lg border border-border bg-bg/50 px-3.5 py-3">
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
