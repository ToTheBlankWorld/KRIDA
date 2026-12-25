import { Compass } from "lucide-react";
import { Link } from "react-router";

import { GlassLinkButton } from "../components/ui/glass-link-button";

/** Shown for a path the application does not route. */
export function NotFoundPage() {
  return (
    <div className="mx-auto flex max-w-md flex-col items-center gap-4 py-24 text-center">
      <Compass className="size-8 text-muted" aria-hidden="true" />
      <div>
        <h1 className="text-lg font-semibold text-text">That screen does not exist</h1>
        <p className="mt-1 text-sm text-muted">
          The address may be mistyped, or the screen may belong to a newer build of the dashboard.
        </p>
      </div>
      <GlassLinkButton variant="secondary">
        <Link to="/">Back to the overview</Link>
      </GlassLinkButton>
    </div>
  );
}
