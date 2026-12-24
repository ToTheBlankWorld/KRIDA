/**
 * Jest transformer backed by SWC.
 *
 * Unlike `@swc/jest`'s async path, this always emits CommonJS so ESM-only
 * packages such as React Router 8 load correctly under Jest's jsdom runner.
 * `jsc.transform.hidden.jest` enables Jest's mock hoisting.
 */
const swc = require("@swc/core");

function options(filename) {
  const typescript = /\.tsx?$/.test(filename);
  return {
    filename,
    sourceMaps: "inline",
    module: { type: "commonjs" },
    jsc: {
      parser: typescript
        ? { syntax: "typescript", tsx: filename.endsWith(".tsx") }
        : { syntax: "ecmascript", jsx: filename.endsWith(".jsx") },
      transform: {
        react: { runtime: "automatic" },
        hidden: { jest: true },
      },
      target: "es2022",
    },
  };
}

module.exports = {
  process(source, filename) {
    return { code: swc.transformSync(source, options(filename)).code };
  },
  async processAsync(source, filename) {
    return { code: (await swc.transform(source, options(filename))).code };
  },
};
