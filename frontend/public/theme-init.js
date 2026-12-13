// Applies the saved theme before first paint so the page never flashes the wrong colours.
// Kept as an external file so the Content-Security-Policy can forbid inline scripts.
(function () {
  try {
    var saved = localStorage.getItem('iceplot-theme');
    if (saved === 'light' || saved === 'dark') document.documentElement.dataset.theme = saved;
  } catch (e) {
    /* Storage may be unavailable (private mode); the system preference applies. */
  }
})();
