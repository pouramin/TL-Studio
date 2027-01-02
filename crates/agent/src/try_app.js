(step) => {
  const norm = (s) => (s || "").replace(/\s+/g, " ").trim().toLowerCase();
  const shown = (el) => el.getClientRects().length > 0;
  const labels = (el) => [el.textContent, el.value, el.getAttribute("aria-label"), el.placeholder,
    el.title, ...[...(el.labels || [])].map((l) => l.textContent)].map(norm).filter(Boolean);
  const find = (target) => {
    try {
      const found = document.querySelector(target);
      if (found) return found;
    } catch {}
    const wanted = norm(target);
    const all = [...document.querySelectorAll("button, a, input, textarea, select, [role=button], [onclick], label, summary")].filter(shown);
    return all.find((el) => labels(el).includes(wanted)) || all.find((el) => labels(el).some((l) => l.includes(wanted)));
  };
  const text = (el) => norm(el === document.body ? el.innerText : el.innerText + " " + (el.value || ""));

  if (step.action === "expect" || step.action === "expect_gone") {
    const where = step.target ? find(step.target) : document.body;
    const there = !!where && text(where).includes(norm(step.value));
    if (there === (step.action === "expect")) return "";
    return step.action === "expect" ? "the text is not there; the page shows: " + text(document.body).slice(0, 300) : "the text is still there";
  }
  let el = step.target && find(step.target);
  if (!el) return "nothing found to " + step.action;
  if (el.tagName === "LABEL" && el.control) el = el.control;
  if (el.disabled) return "it is disabled";
  if (step.action === "click") el.click();
  else if (step.action === "type") {
    el.focus();
    const proto = el.tagName === "SELECT" ? HTMLSelectElement : el.tagName === "TEXTAREA" ? HTMLTextAreaElement : HTMLInputElement;
    Object.getOwnPropertyDescriptor(proto.prototype, "value")?.set.call(el, step.value || "");
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  } else if (step.action === "enter") {
    const go = el.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    if (go && el.form) el.form.requestSubmit();
  } else return "unknown action " + step.action;
  return "";
}
