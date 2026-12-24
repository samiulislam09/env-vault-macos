// Runs before React mounts so the first paint already uses the saved theme.
// Keep the storage key and logic in sync with src/lib/theme.ts.
(function () {
  var pref = "light"; // default for anyone who hasn't chosen a theme yet
  try {
    var saved = localStorage.getItem("localvault.theme");
    if (saved === "light" || saved === "dark" || saved === "system") pref = saved;
  } catch (e) {}
  var dark =
    pref === "dark" ||
    (pref === "system" &&
      !(window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches));
  document.documentElement.dataset.theme = dark ? "dark" : "light";
})();
