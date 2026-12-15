import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";

import { ThemeProvider, useTheme } from "./theme";

function Probe() {
  const { theme, setTheme, toggleTheme } = useTheme();
  return (
    <div>
      <span data-testid="theme">{theme}</span>
      <button type="button" onClick={toggleTheme}>
        Toggle
      </button>
      <button type="button" onClick={() => setTheme("light")}>
        Force light
      </button>
    </div>
  );
}

describe("theme", () => {
  it("starts dark and applies the choice to the document", async () => {
    document.documentElement.dataset["theme"] = "dark";
    render(
      <ThemeProvider>
        <Probe />
      </ThemeProvider>,
    );

    expect(screen.getByTestId("theme")).toHaveTextContent("dark");
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Toggle" }));

    expect(screen.getByTestId("theme")).toHaveTextContent("light");
    expect(document.documentElement.dataset["theme"]).toBe("light");
    expect(localStorage.getItem("krida.theme")).toBe("light");
  });

  it("restores the saved theme on a reload", () => {
    // The pre-paint script in index.html has already applied the stored theme;
    // the provider must adopt that value rather than overwriting it.
    localStorage.setItem("krida.theme", "light");
    document.documentElement.dataset["theme"] = "light";

    render(
      <ThemeProvider>
        <Probe />
      </ThemeProvider>,
    );

    expect(screen.getByTestId("theme")).toHaveTextContent("light");
    expect(document.documentElement.dataset["theme"]).toBe("light");
  });

  it("updates the browser chrome colour with the theme", async () => {
    const meta = document.createElement("meta");
    meta.name = "theme-color";
    meta.content = "#080c11";
    document.head.append(meta);

    render(
      <ThemeProvider>
        <Probe />
      </ThemeProvider>,
    );

    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Force light" }));
    expect(meta.getAttribute("content")).toBe("#f1f5f9");

    meta.remove();
  });
});
