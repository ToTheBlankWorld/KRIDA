import { Toaster as Sonner } from "sonner";

import { useTheme } from "../app/theme";

/** Toast host, themed with the rest of the application. */
export function Toaster() {
  const { theme } = useTheme();
  return (
    <Sonner
      theme={theme}
      position="bottom-right"
      richColors={false}
      closeButton
      toastOptions={{
        style: {
          background: "var(--krida-surface)",
          border: "1px solid var(--krida-border)",
          color: "var(--krida-text)",
        },
      }}
    />
  );
}
