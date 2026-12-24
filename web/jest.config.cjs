/** Jest configuration for the KRIDA dashboard. */
module.exports = {
  testEnvironment: "jsdom",
  setupFiles: ["<rootDir>/src/test/environment.cjs"],
  setupFilesAfterEnv: ["<rootDir>/src/test/setup.ts"],
  testMatch: ["<rootDir>/src/**/*.test.{ts,tsx}"],
  transform: {
    "^.+\\.(t|j)sx?$": "<rootDir>/src/test/swcTransformer.cjs",
  },
  moduleNameMapper: {
    "^@/(.*)$": "<rootDir>/src/$1",
    "\\.(css|less|scss)$": "<rootDir>/src/test/styleMock.cjs",
  },
  // React Router 8 is ESM-only, so let SWC transform dependencies when Jest
  // loads them as CommonJS.
  transformIgnorePatterns: [],
  restoreMocks: true,
};
