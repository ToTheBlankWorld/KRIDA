import js from "@eslint/js";
import globals from "globals";
import reactHooks from "eslint-plugin-react-hooks";
import reactRefresh from "eslint-plugin-react-refresh";
import tseslint from "typescript-eslint";

export default tseslint.config(
  // Liquid Glass UI is vendored verbatim from its MIT source (see
  // src/components/liquid-glass/README note in docs) and is type-checked by
  // `tsc` but not linted against this repository's stricter rules.
  { ignores: ["dist", "node_modules", "coverage", "src/components/liquid-glass"] },
  {
    files: ["**/*.{ts,tsx}"],
    extends: [
      js.configs.recommended,
      ...tseslint.configs.recommendedTypeChecked,
      reactHooks.configs.flat.recommended,
      reactRefresh.configs.recommended,
    ],
    languageOptions: {
      ecmaVersion: 2022,
      globals: globals.browser,
      parserOptions: {
        projectService: true,
        tsconfigRootDir: import.meta.dirname,
      },
    },
    rules: {
      // A dropped promise is how a failed test setup and a failed submit both
      // become silent. The type-aware rules are the reason for this config.
      "@typescript-eslint/no-floating-promises": "error",
      "@typescript-eslint/no-misused-promises": [
        "error",
        { checksVoidReturn: { attributes: false } },
      ],
      "@typescript-eslint/consistent-type-imports": [
        "error",
        { prefer: "type-imports" },
      ],
      "no-console": ["error", { allow: ["warn", "error"] }],
      eqeqeq: ["error", "always"],
      // Context modules legitimately export their hook beside their provider.
      // Everything else stays a component-only module so Fast Refresh works.
      "react-refresh/only-export-components": [
        "error",
        {
          allowConstantExport: true,
          allowExportNames: [
            "useAuth",
            "useLive",
            "useTheme",
            "socketUrl",
            "breadcrumbs",
            "buttonVariants",
            "badgeVariants",
          ],
        },
      ],
    },
  },
  {
    files: ["**/*.test.{ts,tsx}", "src/test/**/*.{ts,tsx}"],
    languageOptions: {
      globals: globals.jest,
    },
    rules: {
      // Tests may reach for a cast when proving a malformed payload is rejected.
      "@typescript-eslint/no-unsafe-assignment": "off",
      "@typescript-eslint/no-unsafe-argument": "off",
      "@typescript-eslint/no-explicit-any": "off",
    },
  },
  {
    files: ["**/*.{js,mjs,cjs}"],
    extends: [js.configs.recommended],
    languageOptions: {
      ecmaVersion: 2023,
      globals: { ...globals.browser, ...globals.node },
    },
    rules: {
      // A catch binding that is deliberately ignored is still a documented
      // decision, not an oversight.
      "no-unused-vars": ["error", { caughtErrorsIgnorePattern: "^_" }],
    },
  },
);
