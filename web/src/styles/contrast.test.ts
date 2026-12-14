import { describe, expect, it } from "vitest";

import CSS from "../styles/index.css?raw";

/**
 * Contrast check for both themes.
 *
 * The palette lives in one CSS file, so the check reads the file the browser
 * will load rather than a copy of the numbers in JavaScript. A token that is
 * changed to look nicer but fails WCAG AA fails this test, and the person
 * changing it sees the ratio that failed.
 */

function block(selector: string): Record<string, string> {
  const escaped = selector.replace(/[[\]"=]/g, (character) => `\\${character}`);
  const match = new RegExp(`${escaped}\\s*\\{([^}]*)\\}`).exec(CSS);
  if (match === null) throw new Error(`no ${selector} block in index.css`);
  const tokens: Record<string, string> = {};
  for (const line of match[1].split(";")) {
    const declaration = /^\s*(--krida-[a-z0-9-]+)\s*:\s*(#[0-9a-fA-F]{6})\s*$/.exec(line);
    if (declaration !== null) tokens[declaration[1]] = declaration[2].toLowerCase();
  }
  return tokens;
}

const DARK = block(":root");
const LIGHT = block('[data-theme="light"]');

function channel(value: number): number {
  const scaled = value / 255;
  return scaled <= 0.04045 ? scaled / 12.92 : ((scaled + 0.055) / 1.055) ** 2.4;
}

function luminance(hex: string): number {
  const value = hex.replace("#", "");
  const red = channel(Number.parseInt(value.slice(0, 2), 16));
  const green = channel(Number.parseInt(value.slice(2, 4), 16));
  const blue = channel(Number.parseInt(value.slice(4, 6), 16));
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
}

/** WCAG 2.x contrast ratio. */
function contrast(foreground: string, background: string): number {
  const a = luminance(foreground);
  const b = luminance(background);
  const [lighter, darker] = a > b ? [a, b] : [b, a];
  return (lighter + 0.05) / (darker + 0.05);
}

/** Body and label text against the surfaces it is actually drawn on. */
const TEXT_PAIRS: Array<[foreground: string, background: string]> = [
  ["text", "bg"],
  ["text", "surface"],
  ["muted", "bg"],
  ["muted", "surface"],
  ["accent-text", "accent"],
  ["critical", "surface"],
  ["warning", "surface"],
  ["info", "surface"],
  ["success", "surface"],
];

/** Focus rings and the accent are non-text UI, held to 3:1. */
const UI_PAIRS: Array<[foreground: string, background: string]> = [
  ["focus", "bg"],
  ["accent", "bg"],
];

function token(palette: Record<string, string>, name: string): string {
  const value = palette[`--krida-${name}`];
  if (value === undefined) throw new Error(`palette is missing --krida-${name}`);
  return value;
}

for (const [theme, palette] of [
  ["dark", DARK],
  ["light", LIGHT],
] as const) {
  describe(`${theme} theme contrast`, () => {
    for (const [foreground, background] of TEXT_PAIRS) {
      it(`${foreground} on ${background} meets AA for text`, () => {
        const ratio = contrast(token(palette, foreground), token(palette, background));
        expect(ratio, `${foreground} on ${background} is ${ratio.toFixed(2)}:1`).toBeGreaterThanOrEqual(
          4.5,
        );
      });
    }

    for (const [foreground, background] of UI_PAIRS) {
      it(`${foreground} on ${background} meets AA for non-text`, () => {
        const ratio = contrast(token(palette, foreground), token(palette, background));
        expect(ratio, `${foreground} on ${background} is ${ratio.toFixed(2)}:1`).toBeGreaterThanOrEqual(
          3,
        );
      });
    }
  });
}

describe("theme completeness", () => {
  it("defines every colour token in the light theme", () => {
    // Fonts are deliberately shared; everything else must be restated so a
    // light-mode screen never inherits a dark background by omission.
    const missing = Object.keys(DARK).filter(
      (name) => !name.startsWith("--krida-font-") && LIGHT[name] === undefined,
    );
    expect(missing).toEqual([]);
  });

  it("does not define a light-only colour that has no dark default", () => {
    const extra = Object.keys(LIGHT).filter((name) => DARK[name] === undefined);
    expect(extra).toEqual([]);
  });
});
