/*
 * Applies the saved theme before the first paint.
 *
 * This file is intentionally separate and unbundled: it has to run before the
 * module graph loads, and the server's Content-Security-Policy forbids inline
 * script. It reads only a preference; no credential, token or user data is
 * stored in localStorage (the session is an httpOnly cookie).
 */
(function () {
  try {
    var stored = localStorage.getItem("krida.theme");
    var theme =
      stored === "light" || stored === "dark"
        ? stored
        : window.matchMedia("(prefers-color-scheme: light)").matches
          ? "light"
          : "dark";
    document.documentElement.dataset.theme = theme;
    var colour = theme === "light" ? "#f1f5f9" : "#070b10";
    var meta = document.querySelector('meta[name="theme-color"]');
    if (meta) meta.setAttribute("content", colour);
  } catch (_error) {
    // Storage can be unavailable in a locked-down browser. Dark stays.
  }
})();
