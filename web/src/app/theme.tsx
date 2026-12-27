import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import type { ReactNode } from "react";
import { flushSync } from "react-dom";

export type Theme = "dark" | "light";
export type ThemeOrigin = { x: number; y: number };

const STORAGE_KEY = "krida.theme";
const THEME_COLOUR: Record<Theme, string> = {
  dark: "#03060d",
  light: "#ffffff",
};

interface ThemeContextValue {
  theme: Theme;
  setTheme: (theme: Theme) => void;
  toggleTheme: (origin?: ThemeOrigin) => void;
}

function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

const ThemeContext = createContext<ThemeContextValue | null>(null);

/** Reads the theme the pre-paint script already applied. */
function initialTheme(): Theme {
  if (typeof document !== "undefined") {
    const applied = document.documentElement.dataset["theme"];
    if (applied === "light" || applied === "dark") return applied;
  }
  if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
    return window.matchMedia("(prefers-color-scheme: light)").matches
      ? "light"
      : "dark";
  }
  return "dark";
}

function applyTheme(theme: Theme): void {
  if (typeof document === "undefined") return;
  document.documentElement.dataset["theme"] = theme;
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta !== null) meta.setAttribute("content", THEME_COLOUR[theme]);
  try {
    localStorage.setItem(STORAGE_KEY, theme);
  } catch {
    // A browser that refuses storage still gets the theme for this page.
  }
}

/** Holds the theme and keeps the document, storage and meta tag in agreement. */
export function ThemeProvider({ children }: { children: ReactNode }) {
  const [theme, setThemeState] = useState<Theme>(initialTheme);
  const currentTheme = useRef(theme);
  const fallbackTimer = useRef<number | undefined>(undefined);

  useEffect(() => {
    applyTheme(theme);
  }, [theme]);

  const changeTheme = useCallback((next: Theme, origin?: ThemeOrigin) => {
    if (currentTheme.current === next) return;
    currentTheme.current = next;
    const root = document.documentElement;
    const reduced = prefersReducedMotion();

    if (!reduced) {
      // Anchor the ambient wash at the toggle, then let colors crossfade.
      root.style.setProperty(
        "--theme-origin-x",
        origin !== undefined ? `${origin.x}px` : "50vw",
      );
      root.style.setProperty(
        "--theme-origin-y",
        origin !== undefined ? `${origin.y}px` : "50vh",
      );
      root.classList.add("theme-crossfade");
      // Read a layout value so the browser commits the old colors with the
      // transition property already active before the palette swaps.
      void root.offsetWidth;
      if (fallbackTimer.current !== undefined) {
        window.clearTimeout(fallbackTimer.current);
      }
      fallbackTimer.current = window.setTimeout(() => {
        root.classList.remove("theme-crossfade");
        fallbackTimer.current = undefined;
      }, 420);
    }

    // Reduced-motion users get the same immediate, accessible theme swap.
    applyTheme(next);
    flushSync(() => setThemeState(next));
  }, []);

  const setTheme = useCallback(
    (next: Theme) => {
      changeTheme(next);
    },
    [changeTheme],
  );

  const toggleTheme = useCallback(
    (origin?: ThemeOrigin) => {
      changeTheme(theme === "dark" ? "light" : "dark", origin);
    },
    [changeTheme, theme],
  );

  const value = useMemo(
    () => ({ theme, setTheme, toggleTheme }),
    [theme, setTheme, toggleTheme],
  );

  return <ThemeContext.Provider value={value}>{children}</ThemeContext.Provider>;
}

export function useTheme(): ThemeContextValue {
  const context = useContext(ThemeContext);
  if (context === null) {
    throw new Error("useTheme must be used inside ThemeProvider");
  }
  return context;
}
