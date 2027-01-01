"use strict";

const STRINGS = {
  fa: {
    undo: "برگرداندن", redo: "دوباره اعمال کن", settings: "تنظیمات", send: "بفرست", stop: "توقف",
    preview: "پیش‌نمایش", changes: "تغییرات", reload: "تازه‌سازی", openTab: "در برگه‌ی جدید",
    noPreview: "هنوز چیزی برای نمایش نیست. بنویس چه برنامه‌ای می‌خواهی.",
    askTitle: "برای ادامه اجازه لازم است:", allow: "اجازه می‌دهم", allowAlways: "همیشه همین را اجازه بده", deny: "نه",
    askNetwork: "این دستور به اینترنت دسترسی پیدا می‌کند.", askPlain: "این دستور روی کامپیوتر شما اجرا می‌شود.",
    language: "زبان", service: "سرویس هوش مصنوعی", key: "کلید API", model: "مدل",
    loadModels: "فهرست مدل‌ها", close: "بستن", save: "ذخیره",
    keySaved: "کلید ذخیره شده است. برای عوض‌کردن، کلید جدید بنویس.", keyNeeded: "کلید را از سایت همان سرویس بگیر.",
    kept: "ذخیره شد. محل نگه‌داری کلید: ", saved: "ذخیره شد.", loading: "کمی صبر کن…", modelsFound: " مدل پیدا شد. داخل کادر مدل بنویس تا انتخاب کنی.",
    projects: "پروژه‌ها", newProject: "پروژه‌ی جدید", create: "بساز", openFolder: "یا باز کردن یک پوشه‌ی موجود", open: "باز کن",
    choose: "انتخاب پروژه", madeIn: "ساخته می‌شود در: ",
    placeholder: "مثلاً: یک دفترچه‌ی خرج روزانه بساز", working: "در حال کار…",
    done: "✓ انجام شد", stopped: "متوقف شد. اگر فایلی تغییر کرده، با «برگرداندن» برمی‌گردد.",
    notDone: "کار تمام نشد: ", stillFailing: "این بررسی‌ها هنوز رد می‌شوند: ", notVerified: "تغییر انجام شد ولی بررسی نشد: ",
    weakened: "بررسی‌ها گذشتند، ولی همین کار متن آن‌ها را عوض کرده: ", turnLimit: "به سقف تعداد مرحله‌ها رسید.", tokenLimit: "به سقف توکن رسید.",
    checking: "در حال بررسی برنامه…", passed: "✓ ", failed: "✗ ", details: "جزئیات",
    filesChanged: " فایل تغییر کرد", seeChanges: "دیدن تغییرات", added: "جدید", removed: "حذف‌شده", changed: "تغییرکرده",
    undone: "کار قبلی برگردانده شد.", redone: "دوباره اعمال شد.", allowed: "اجازه داده شد: ", denied: "اجازه داده نشد: ",
    publish: "انتشار", publishSteps: "فایل site.zip دانلود شد. برای گذاشتن برنامه روی اینترنت، آن را در صفحه‌ی زیر رها کنید.",
    publishPublic: "هر چه در این فایل است برای همه دیده می‌شود. اطلاعاتی که در مرورگر خود ذخیره کرده‌اید داخل آن نیست.",
    browserCheck: "بررسی در مرورگر", consistency: "هماهنگی بخش‌ها",
    noChanges: "در این گفتگو هنوز فایلی تغییر نکرده.",
    wrongAddress: "این صفحه دیگر معتبر نیست. آدرسی را که برنامه موقع اجرا نشان می‌دهد باز کن.",
    confirmRun: "روی این کامپیوتر محیط محدودی برای اجرا نیست. این دستور با دسترسی کامل اجرا شود؟", runApp: "اجرای برنامه", stopApp: "توقف برنامه",
    offline: "ارتباط با برنامه قطع شد. اگر آن را بسته‌ای، دوباره اجرایش کن.", tokens: " توکن",
    tools: { read_file: "خواندن", write_file: "نوشتن", edit_file: "ویرایش", edit_lines: "ویرایش", search: "جستجو",
      list_files: "فهرست فایل‌ها", find_symbol: "پیدا کردن", outline: "مرور", callers: "محل‌های استفاده از", run_command: "اجرای دستور" },
  },
  en: {
    undo: "Undo", redo: "Redo", settings: "Settings", send: "Send", stop: "Stop",
    preview: "Preview", changes: "Changes", reload: "Reload", openTab: "Open in new tab",
    noPreview: "Nothing to show yet. Say what app you want.",
    askTitle: "Permission is needed to go on:", allow: "Allow", allowAlways: "Always allow this one", deny: "No",
    askNetwork: "This command will use the internet.", askPlain: "This command runs on your computer.",
    language: "Language", service: "AI service", key: "API key", model: "Model",
    loadModels: "List models", close: "Close", save: "Save",
    keySaved: "A key is saved. Type a new one to replace it.", keyNeeded: "Get a key from that service's website.",
    kept: "Saved. The key is kept in: ", saved: "Saved.", loading: "One moment…", modelsFound: " models found. Type in the model box to pick one.",
    projects: "Projects", newProject: "New project", create: "Create", openFolder: "Or open an existing folder", open: "Open",
    choose: "Choose a project", madeIn: "Made in: ",
    placeholder: "For example: make a daily expense notebook", working: "Working…",
    done: "✓ Done", stopped: "Stopped. If files changed, Undo brings them back.",
    notDone: "Not finished: ", stillFailing: "These checks still fail: ", notVerified: "Changed, but not checked: ",
    weakened: "The checks pass, but this task changed what they run: ", turnLimit: "The step limit was reached.", tokenLimit: "The token limit was reached.",
    checking: "Checking the app…", passed: "✓ ", failed: "✗ ", details: "Details",
    filesChanged: " files changed", seeChanges: "See changes", added: "new", removed: "removed", changed: "changed",
    undone: "The last task was taken back.", redone: "Put back again.", allowed: "Allowed: ", denied: "Not allowed: ",
    publish: "Publish", publishSteps: "site.zip was downloaded. To put the app online, drop it on the page below.",
    publishPublic: "Everything in the file will be public. What you saved in your own browser is not in it.",
    browserCheck: "browser check", consistency: "parts agree",
    noChanges: "No file has changed in this conversation yet.",
    wrongAddress: "This page is no longer valid. Open the address the program shows when it starts.",
    confirmRun: "This computer has no confinement for commands. Run this one with full access?", runApp: "Run the app", stopApp: "Stop the app",
    offline: "Lost contact with the program. If you closed it, start it again.", tokens: " tokens",
    tools: { read_file: "Reading", write_file: "Writing", edit_file: "Editing", edit_lines: "Editing", search: "Searching",
      list_files: "Listing files", find_symbol: "Finding", outline: "Looking through", callers: "Uses of", run_command: "Running" },
  },
};

const $ = (id) => document.getElementById(id);

// The token arrives in the address once and stays in this tab.
if (location.hash.length > 1) {
  sessionStorage.setItem("tl-token", location.hash.slice(1));
  history.replaceState(null, "", location.pathname);
}
const token = sessionStorage.getItem("tl-token") || "";

let lang = navigator.language.startsWith("fa") ? "fa" : "en";
let info = null;
let seen = { epoch: -1, after: 0, version: -1, ask: 0 };
let answerBox = null;
let changes = [];
let events = []; // the conversation, to draw again in another language

const t = (key) => STRINGS[lang][key];

async function api(path, body = {}) {
  const response = await fetch("api/" + path, {
    method: "POST",
    headers: { "X-TL-Token": token },
    body: JSON.stringify(body),
  });
  const data = response.status === 403 ? { error: "403" } : await response.json();
  if (!response.ok) throw new Error(data.error);
  return data;
}

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function applyLanguage() {
  document.documentElement.lang = lang;
  document.documentElement.dir = lang === "fa" ? "rtl" : "ltr";
  document.querySelectorAll("[data-t]").forEach((node) => (node.textContent = t(node.dataset.t)));
  $("task").placeholder = t("placeholder");
  $("working").textContent = t("working");
}

/* The conversation */

function add(node) {
  const log = $("log");
  const atEnd = log.scrollHeight - log.scrollTop - log.clientHeight < 80;
  log.append(node);
  if (atEnd) log.scrollTop = log.scrollHeight;
  return node;
}

const note = (text, kind = "") => add(element("div", "note " + kind, text));

function withDetails(node, text) {
  const details = element("details");
  details.append(element("summary", "", t("details")), element("pre", "", text));
  details.querySelector("pre").dir = "ltr";
  node.append(details);
}

function reasonText(reason) {
  const known = [
    ["still failing: ", "stillFailing"],
    ["changed but not verified: ", "notVerified"],
    ["the checks pass, but this task changed what they run: ", "weakened"],
  ];
  for (const [start, key] of known) {
    if (reason.startsWith(start)) return t(key) + reason.slice(start.length);
  }
  if (reason.startsWith("turn limit")) return t("turnLimit");
  if (reason.startsWith("token limit")) return t("tokenLimit");
  return t("notDone") + reason;
}

function show(event) {
  if (event.t !== "text") answerBox = null;
  switch (event.t) {
    case "user": {
      const node = add(element("div", "msg user", event.text));
      node.dir = "auto";
      break;
    }
    case "text":
      if (!answerBox) {
        answerBox = add(element("div", "msg"));
        answerBox.dir = "auto";
      }
      answerBox.append(event.text);
      $("log").scrollTop = $("log").scrollHeight;
      break;
    case "tool": {
      const node = note((t("tools")[event.name] || event.name) + " ");
      const detail = element("bdi", "", event.detail);
      detail.dir = "ltr";
      node.append(detail);
      break;
    }
    case "tool_error":
      withDetails(note("✗", "bad"), event.text);
      break;
    case "checking":
      note(t("checking"));
      break;
    case "check": {
      const node = note(t(event.passed ? "passed" : "failed"), event.passed ? "good" : "bad");
      const known = { "browser check": "browserCheck", "consistency check": "consistency" }[event.label];
      const label = element("bdi", "", known ? t(known) : event.label);
      if (!known) label.dir = "ltr";
      node.append(label);
      if (!event.passed) withDetails(node, event.output);
      break;
    }
    case "asked":
      note(t(event.yes ? "allowed" : "denied") + event.command);
      break;
    case "changes": {
      changes = event.files;
      const card = element("div", "card");
      card.append(element("p", "", changes.length.toLocaleString(lang) + t("filesChanged")));
      const button = element("button", "quiet", t("seeChanges"));
      button.onclick = () => tab("changes");
      card.append(button);
      add(card);
      showChanges();
      break;
    }
    case "end": {
      const text = event.ok ? t("done") : event.reason === "stopped" ? t("stopped") : reasonText(event.reason);
      note(text, event.ok ? "good" : "bad");
      break;
    }
    case "error": {
      note(event.text, "bad").dir = "auto";
      break;
    }
    case "undo":
    case "redo":
      note(t(event.t === "undo" ? "undone" : "redone"));
      changes = [];
      showChanges();
      break;
  }
}

function draw() {
  $("log").replaceChildren();
  answerBox = null;
  changes = [];
  events.forEach(tryShow);
  showChanges();
}

// A damaged saved conversation must not stop the page.
function tryShow(event) {
  try {
    show(event);
  } catch (error) {
    console.warn(error);
  }
}

function showChanges() {
  const pane = $("changes-pane");
  pane.replaceChildren();
  if (!changes.length) {
    pane.append(element("p", "empty", t("noChanges")));
    return;
  }
  for (const file of changes) {
    const title = element("h3");
    const path = element("bdi", "", file.path);
    path.dir = "ltr";
    title.append(path, " · " + t(file.kind));
    const diff = element("pre", "diff");
    diff.dir = "ltr";
    for (const line of file.diff.split("\n")) {
      const kind = line.startsWith("+") ? "add" : line.startsWith("-") ? "remove" : "";
      diff.append(element("span", kind, line || " "));
    }
    pane.append(title, diff);
  }
}

/* The app being built */

function appUrl() {
  if (!info || !info.project) return null;
  if (info.dev.url) return info.dev.url;
  return info.hasPage ? info.previewUrl : null;
}

function reloadPreview() {
  const url = appUrl();
  const frame = $("preview");
  frame.hidden = !url;
  $("no-preview").hidden = !!url;
  $("open-app").hidden = !url;
  $("reload").hidden = !url;
  if (url) {
    frame.src = url;
    $("open-app").href = url;
  } else {
    frame.removeAttribute("src");
  }
}

function tab(name) {
  for (const other of ["preview", "changes"]) {
    $("tab-" + other).classList.toggle("on", other === name);
    $(other + "-pane").hidden = other !== name;
  }
}

/* Settings and projects */

async function refresh() {
  const before = appUrl();
  info = await api("info");
  const other = info.lang && info.lang !== lang;
  if (other) lang = info.lang;
  applyLanguage();
  if (other) draw();
  $("project-button").textContent = info.project ? info.project.name : t("choose");
  $("undo").disabled = !info.canUndo || info.busy;
  $("redo").disabled = !info.canRedo || info.busy;
  $("publish").hidden = !info.canPublish;
  $("dev").hidden = !info.dev.available;
  $("dev").textContent = t(info.dev.running ? "stopApp" : "runApp");
  $("dev").title = info.dev.available || "";
  if (appUrl() !== before || !$("preview").src) reloadPreview();
  showChanges();
}

function fillProviders() {
  const select = $("provider");
  select.replaceChildren(
    ...info.providers.map((p) => {
      const option = element("option", "", p.name + (p.connected ? " ✓" : ""));
      option.value = p.id;
      return option;
    }),
  );
  select.value = info.provider || info.providers[0].id;
  providerChosen();
}

function providerChosen() {
  const provider = info.providers.find((p) => p.id === $("provider").value);
  $("key-row").hidden = !provider.needsKey;
  $("key").value = "";
  $("key-hint").textContent = t(provider.connected ? "keySaved" : "keyNeeded");
  $("model").value = (provider.id === info.provider && info.model) || provider.model || "";
  $("models").replaceChildren();
}

function openSettings() {
  $("lang").value = lang;
  $("settings-note").textContent = "";
  fillProviders();
  $("settings").showModal();
}

function openProjects() {
  $("project-note").textContent = "";
  $("project-name").value = "";
  $("projects-dir").textContent = t("madeIn") + (info.projectsDir || "");
  $("recent").replaceChildren(
    ...info.projects.map((p) => {
      const button = element("button", "quiet", p.name);
      button.type = "button";
      button.title = p.path;
      button.onclick = () => openProject({ path: p.path });
      return button;
    }),
  );
  $("projects").showModal();
}

async function openProject(body) {
  try {
    await api("project", body);
    $("projects").close();
    await refresh();
    reloadPreview();
  } catch (error) {
    $("project-note").textContent = error.message;
  }
}

/* Wiring */

const failed = (error) => note(error.message, "bad");

$("composer").onsubmit = async (e) => {
  e.preventDefault();
  const text = $("task").value.trim();
  if (!text) return;
  if (!info.project) return openProjects();
  if (!info.provider) return openSettings();
  try {
    await api("task", { text });
    $("task").value = "";
  } catch (error) {
    failed(error);
  }
};
$("task").onkeydown = (e) => {
  if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
    e.preventDefault();
    $("composer").requestSubmit();
  }
};
/* Not window.confirm: some desktop webviews do not show it. */
function ask(question, detail) {
  $("confirm-question").textContent = question;
  $("confirm-detail").textContent = detail;
  $("confirm").returnValue = "";
  $("confirm").showModal();
  return new Promise((answer) => {
    $("confirm").onclose = () => answer($("confirm").returnValue === "yes");
  });
}
$("stop").onclick = () => api("stop").catch(failed);
$("undo").onclick = () => api("undo").catch(failed);
$("redo").onclick = () => api("redo").catch(failed);
$("dev").onclick = async () => {
  try {
    const start = !info.dev.running;
    const { confirm: script } = await api("dev", { start });
    if (script !== undefined && await ask(t("confirmRun"), script)) {
      await api("dev", { start, confirmed: true });
    }
  } catch (error) {
    failed(error);
  }
};
$("reload").onclick = reloadPreview;
$("publish").onclick = async () => {
  const response = await fetch("api/publish", { method: "POST", headers: { "X-TL-Token": token } });
  if (!response.ok) return failed(new Error((await response.json()).error));
  const link = element("a");
  link.href = URL.createObjectURL(await response.blob());
  link.download = "site.zip";
  link.click();
  URL.revokeObjectURL(link.href);
  $("published").showModal();
};
$("tab-preview").onclick = () => tab("preview");
$("tab-changes").onclick = () => tab("changes");
$("settings-button").onclick = openSettings;
$("project-button").onclick = openProjects;
$("provider").onchange = providerChosen;
$("lang").onchange = async () => {
  await api("settings", { lang: $("lang").value });
  await refresh();
  providerChosen();
};
$("load-models").onclick = async () => {
  $("settings-note").textContent = t("loading");
  try {
    const { models } = await api("models", { provider: $("provider").value, key: $("key").value });
    $("models").replaceChildren(...models.map((m) => new Option(m, m)));
    $("settings-note").textContent = models.length.toLocaleString(lang) + t("modelsFound");
  } catch (error) {
    $("settings-note").textContent = error.message;
  }
};
$("settings-form").onsubmit = async (e) => {
  e.preventDefault();
  $("settings-note").textContent = t("loading");
  try {
    const { kept } = await api("connect", { provider: $("provider").value, key: $("key").value, model: $("model").value.trim() });
    $("key").value = "";
    await refresh();
    if (kept) {
      // Where a secret went is worth reading before the window closes.
      $("settings-note").textContent = t("kept") + kept;
    } else {
      $("settings").close();
    }
  } catch (error) {
    $("settings-note").textContent = error.message;
  }
};
$("project-form").onsubmit = (e) => {
  e.preventDefault();
  openProject({ new: $("project-name").value });
};
$("open-path").onclick = () => openProject({ path: $("project-path").value });
document.querySelectorAll("[data-close]").forEach((b) => (b.onclick = () => b.closest("dialog").close()));
for (const [id, answer] of [["ask-yes", "yes"], ["ask-always", "always"], ["ask-no", "no"]]) {
  $(id).onclick = () => api("answer", { id: seen.ask, answer }).catch(failed);
}

/* Following what happens */

async function follow() {
  let lost = false;
  let changedOnDisk = false;
  for (;;) {
    try {
      const news = await api("events", seen);
      lost = false;
      if (news.epoch !== seen.epoch) {
        events = [];
        draw();
      }
      events.push(...news.events);
      news.events.forEach(tryShow);
      if (news.events.some((e) => ["end", "undo", "redo"].includes(e.t))) changedOnDisk = true;
      const newer = news.version !== seen.version || news.epoch !== seen.epoch;
      seen = { epoch: news.epoch, after: news.from + news.events.length, version: news.version, ask: news.ask ? news.ask.id : 0 };
      $("ask").hidden = !news.ask;
      if (news.ask) {
        $("ask-command").textContent = news.ask.command;
        $("ask-why").textContent = t(news.ask.command.endsWith("network)") ? "askNetwork" : "askPlain");
      }
      $("stop").hidden = $("working").hidden = !news.busy;
      $("send").disabled = news.busy;
      if (newer) await refresh();
      if (changedOnDisk) reloadPreview();
      changedOnDisk = false;
    } catch (error) {
      if (!lost) note(t(error.message === "403" ? "wrongAddress" : "offline"), "bad");
      lost = true;
      await new Promise((done) => setTimeout(done, 2000));
    }
  }
}

(async () => {
  applyLanguage();
  try {
    await refresh();
    if (!info.provider) openSettings();
    else if (!info.project) openProjects();
  } catch (error) {
    note(error.message, "bad");
  }
  follow();
})();
