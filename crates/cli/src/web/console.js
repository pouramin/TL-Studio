// Added to the pages of the preview only: tells the editor around them what
// the page prints and what breaks in it. Published files do not have it.
(function () {
  if (parent === window) return;
  const send = (level, text, where) =>
    parent.postMessage({ tl: "console", level, text: String(text).slice(0, 2000), where: where || "" }, "*");
  const show = (value) => {
    if (value instanceof Error) return value.stack || value.message;
    if (typeof value !== "object" || value === null) return String(value);
    try {
      return JSON.stringify(value);
    } catch {
      return String(value);
    }
  };
  for (const level of ["log", "info", "warn", "error"]) {
    const original = console[level];
    console[level] = (...args) => {
      send(level, args.map(show).join(" "));
      original.apply(console, args);
    };
  }
  const place = (url, line, column) =>
    url && line ? url.replace(location.origin + "/", "") + ":" + line + ":" + (column || 1) : "";
  addEventListener(
    "error",
    (e) => {
      if (e.target && e.target !== window) {
        send("error", "could not load " + (e.target.src || e.target.href || "a file"));
      } else {
        send("error", e.message, place(e.filename, e.lineno, e.colno));
      }
    },
    true,
  );
  addEventListener("unhandledrejection", (e) => send("error", "unhandled: " + show(e.reason)));
  send("load", "");
})();
