/**
 * jsdom does not install a fetch stack or text codecs, and both the API client
 * and the inventory CSV reader rely on them. This runs as a Jest `setupFiles`
 * entry (CommonJS) before any test module is loaded.
 */
const util = require("node:util");

if (typeof globalThis.TextDecoder === "undefined") {
  globalThis.TextDecoder = util.TextDecoder;
  globalThis.TextEncoder = util.TextEncoder;
}

const whatwgFetch = require("whatwg-fetch");

if (typeof globalThis.fetch === "undefined") {
  globalThis.fetch = whatwgFetch.fetch;
  globalThis.Headers = whatwgFetch.Headers;
  globalThis.Request = whatwgFetch.Request;
  globalThis.Response = whatwgFetch.Response;
}
