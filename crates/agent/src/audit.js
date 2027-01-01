(() => {
  const found = [];
  const name = (el) => {
    let text = el.tagName.toLowerCase();
    if (el.id) text += "#" + el.id;
    else if (el.getAttribute("name")) text += "[name=" + el.getAttribute("name") + "]";
    else if (el.getAttribute("src")) text += "[src=" + el.getAttribute("src").slice(0, 60) + "]";
    else if (el.classList.length) text += "." + el.classList[0];
    return text;
  };
  const add = (code, detail) => found.push({ code, detail });
  const all = (selector) => [...document.querySelectorAll(selector)];
  const labelled = (el) =>
    (el.getAttribute("aria-label") || "").trim() ||
    (el.getAttribute("title") || "").trim() ||
    (el.getAttribute("aria-labelledby") || "")
      .split(/\s+/)
      .some((id) => document.getElementById(id)?.textContent.trim());

  if (!document.documentElement.lang.trim()) add("A1", "<html> has no lang");
  if (!document.title.trim()) add("A2", "no <title>");
  if (!document.querySelector('meta[name="viewport"]')) add("A3", "no meta viewport");
  for (const img of all("img")) if (!img.hasAttribute("alt")) add("A4", name(img));
  for (const el of all("input, select, textarea")) {
    if (["hidden", "submit", "button", "reset", "image"].includes(el.type)) continue;
    const label = [...(el.labels || [])].some((l) => l.textContent.trim());
    if (!label && !labelled(el)) add("A5", name(el));
  }
  for (const el of all('button, a[href], input[type="submit"], input[type="button"], [role="button"]')) {
    const text =
      el.textContent.trim() ||
      (el.value || "").trim() ||
      [...el.querySelectorAll("img[alt]")].some((i) => i.alt.trim()) ||
      el.querySelector("svg title");
    if (!text && !labelled(el)) add("A6", name(el));
  }
  const width = document.documentElement.clientWidth;
  if (document.documentElement.scrollWidth > width + 1) {
    const wide = all("body *").find((el) => {
      const box = el.getBoundingClientRect();
      return box.right > width + 1 || box.left < -1;
    });
    add("A7", `page is ${document.documentElement.scrollWidth}px wide at ${width}px` + (wide ? ", e.g. " + name(wide) : ""));
  }
  const ids = new Set();
  for (const el of all("[id]")) {
    if (ids.has(el.id)) add("A8", "#" + el.id);
    ids.add(el.id);
  }
  for (const el of all('input[type="password"]')) {
    if (el.form && el.form.method === "get") add("S4", name(el));
  }
  for (const el of all("script[src]")) {
    if (new URL(el.src).origin !== location.origin && !el.integrity) add("W2", el.src);
  }

  const rgb = (text) => {
    const parts = text.match(/[\d.]+/g);
    return parts && text.startsWith("rgb") ? parts.map(Number) : null;
  };
  const light = ([r, g, b]) => {
    const f = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
  };
  const behind = (el) => {
    for (; el; el = el.parentElement) {
      const style = getComputedStyle(el);
      if (style.backgroundImage !== "none") return null;
      const color = rgb(style.backgroundColor);
      if (color && (color[3] === undefined || color[3] > 0.5)) return color;
    }
    return [255, 255, 255];
  };
  for (const el of all("body *")) {
    if (![...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())) continue;
    const color = rgb(getComputedStyle(el).color);
    const back = behind(el);
    if (!color || !back) continue;
    const [a, b] = [light(color), light(back)].sort((x, y) => y - x);
    if ((a + 0.05) / (b + 0.05) < 4.5) {
      add("W1", name(el));
      break;
    }
  }
  if (!document.querySelector("h1")) add("W4", "no <h1>");
  return JSON.stringify(found);
})()
