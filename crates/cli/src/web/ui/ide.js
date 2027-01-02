"use strict";
// The editor, the file tree, the terminals and the panels under them. Uses
// what app.js declares ($, api, element, t, ask, failed) and vendor.js.

const buffers = new Map(); // path -> {state, locked, saved, mark, dirty}
let current = null;
let editor = null;
let files = [];
const openFolders = new Set();
let rootOpen = true;
let busyNow = false;

/* Asking for a name: window.prompt does not work in every desktop webview. */
function askName(title, value = "") {
  $("name-title").textContent = title;
  $("name-input").value = value;
  $("name").returnValue = "";
  $("name").showModal();
  $("name-input").select();
  return new Promise((done) => {
    $("name").onclose = () => done($("name").returnValue === "ok" ? $("name-input").value.trim() : "");
  });
}

/* The file tree */

async function loadFiles() {
  if (!info || !info.project) {
    files = [];
    return drawTree();
  }
  try {
    const answer = await api("files");
    files = answer.files;
    $("tree-note").textContent = answer.truncated ? t("treeCut") : "";
    drawTree();
  } catch (error) {
    failed(error);
  }
}

const parentOf = (path) => path.slice(0, Math.max(0, path.lastIndexOf("/")));
const nameOf = (path) => path.slice(path.lastIndexOf("/") + 1);
const icon = (name) => {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("class", "icon small");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", "#i-" + name);
  svg.append(use);
  return svg;
};

function rowButton(name, title, action) {
  const button = element("button", "row-button");
  button.type = "button";
  button.title = t(title);
  button.setAttribute("aria-label", t(title));
  button.append(icon(name));
  button.onclick = (e) => {
    e.stopPropagation();
    action();
  };
  return button;
}

function drawTree() {
  const tree = $("tree");
  tree.replaceChildren();
  // The list comes level by level; drawing walks it as a tree.
  const children = new Map();
  for (const file of files) {
    const parent = parentOf(file.path);
    if (!children.has(parent)) children.set(parent, []);
    children.get(parent).push(file);
  }
  const walk = (parent, depth) => {
    for (const file of children.get(parent) || []) {
      const row = element("div", "node" + (file.path === current ? " on" : "") + (file.closed ? " closed" : ""));
      row.style.setProperty("--depth", depth);
      row.tabIndex = 0;
      row.title = file.path;
      const open = openFolders.has(file.path);
      if (file.dir) row.append(icon(open ? "chevron" : "chevron-side"), icon("folder"));
      else row.append(element("span", "gap"), icon("file"));
      row.append(element("span", "label", nameOf(file.path)));
      row.append(
        rowButton("edit", "rename", () => renameFile(file.path)),
        rowButton("trash", "delete", () => deleteFile(file.path, file.dir)),
      );
      row.onclick = () => {
        if (!file.dir) return openFile(file.path);
        open ? openFolders.delete(file.path) : openFolders.add(file.path);
        drawTree();
      };
      row.onkeydown = (e) => e.key === "Enter" && row.click();
      tree.append(row);
      if (file.dir && open) walk(file.path, depth + 1);
    }
  };
  // The project's own folder at the top, so it is clear where the files are.
  if (info?.project) {
    const root = element("div", "node root");
    root.tabIndex = 0;
    root.title = info.project.path;
    root.append(icon(rootOpen ? "chevron" : "chevron-side"), icon("folder"), element("span", "label", info.project.name));
    root.onclick = () => {
      rootOpen = !rootOpen;
      drawTree();
    };
    root.onkeydown = (e) => e.key === "Enter" && root.click();
    tree.append(root);
    if (rootOpen) walk("", 1);
  }
  if (!files.length) tree.append(element("p", "hint", t("noFiles")));
}

async function newEntry(dir) {
  if (!info.project) return openProjects();
  const path = await askName(t(dir ? "newFolder" : "newFile"));
  if (!path) return;
  try {
    await api("create", { path, dir });
    openFolders.add(parentOf(path));
    await loadFiles();
    if (!dir) await openFile(path);
  } catch (error) {
    failed(error);
  }
}

async function renameFile(from) {
  const to = await askName(t("rename"), from);
  if (!to || to === from) return;
  try {
    await api("rename", { from, to });
    for (const path of [...buffers.keys()]) {
      if (path === from || path.startsWith(from + "/")) closeFile(path, true);
    }
    await loadFiles();
  } catch (error) {
    failed(error);
  }
}

async function deleteFile(path, dir) {
  if (!(await ask(t(dir ? "deleteFolderSure" : "deleteSure"), path, t("delete"), t("delete")))) return;
  try {
    await api("delete", { path });
    for (const open of [...buffers.keys()]) {
      if (open === path || open.startsWith(path + "/")) closeFile(open, true);
    }
    await loadFiles();
  } catch (error) {
    failed(error);
  }
}

/* The editor */

function ensureEditor() {
  if (!editor) editor = new TL.EditorView({ parent: $("editor") });
  return editor;
}

/* What the editor knows about the code */

const serverFor = new Map(); // path -> the language server answering for it
const refused = new Set();
let starting = false;
const trail = []; // where the person jumped from

function intelFor(path) {
  const ask_ = async (action, at) => {
    // A server still starting would only queue these up.
    if (starting) return {};
    try {
      return await api("intel/" + action, { path, ...at });
    } catch {
      return {};
    }
  };
  return {
    complete: async (at) => (await ask_("complete", at)).items || [],
    hover: async (at) => (await ask_("hover", at)).text || "",
    definition: async (at) => {
      const places = (await ask_("definition", at)).places || [];
      if (!places.length) return intelNote(t("noDefinition"));
      if (places.length > 1) return showPlaces(at.word, places);
      jump(places[0].path, places[0].line, places[0].column);
    },
    usages: (word) => searchFor(word, { word: true, case: true }),
    back: () => {
      const from = trail.pop();
      if (from) openFile(from.path, from.line, from.column);
      return true;
    },
  };
}

function jump(path, line, column) {
  if (current && editor) {
    const head = editor.state.selection.main.head;
    const at = editor.state.doc.lineAt(head);
    trail.push({ path: current, line: at.number, column: head - at.from + 1 });
    if (trail.length > 50) trail.shift();
  }
  openFile(path, line, column);
}

function intelNote(text, title = "") {
  $("intel-note").textContent = text;
  $("intel-note").title = title;
}

// Says what is answering for this file, and starts it if the person agrees.
async function openIntel(path) {
  const buffer = buffers.get(path);
  if (!buffer || starting) return;
  intelNote("");
  const open = () => api("intel/open", { path, content: buffer.saved });
  try {
    starting = true;
    intelNote(t("loading"));
    let answer = await open();
    if (answer.ask && !refused.has(answer.ask)) {
      if (await ask(t("confirmServer"), answer.ask)) {
        await api("intel/allow", { command: answer.ask });
        answer = await open();
      } else {
        refused.add(answer.ask);
      }
    }
    if (answer.server) serverFor.set(path, answer.server);
    else serverFor.delete(path);
    if (path !== current) return intelNote("");
    if (answer.server) intelNote("✓ " + answer.server, t("serverOn"));
    else if (answer.install) intelNote(t("serverHint"), answer.install);
    else intelNote("");
  } catch {
    intelNote("");
  } finally {
    starting = false;
  }
  if (serverFor.has(path)) checkSoon(path, 0);
}

function makeState(path, content) {
  return TL.state(path, content, {
    intel: intelFor(path),
    readOnly: busyNow,
    save: () => save(),
    changed: (state) => {
      const buffer = buffers.get(path);
      if (!buffer) return;
      const dirty = state.doc.toString() !== buffer.saved;
      if (dirty !== buffer.dirty) {
        buffer.dirty = dirty;
        drawFileTabs();
      }
      checkSoon(path);
    },
  });
}

/* Files that are looked at rather than edited */

const SEEN = /\.(png|jpe?g|gif|webp|avif|bmp|ico|pdf|mp4|m4v|webm|ogv|mp3|wav|ogg|oga|m4a)$/i;
const MARKDOWN = /\.(md|markdown)$/i;

async function viewFile(path) {
  let node;
  if (MARKDOWN.test(path)) {
    node = element("article", "reply");
    node.append(markdown((await api("read", { path })).content));
  } else {
    // In a frame: the preview server lets no other page embed its files.
    node = element("iframe");
    node.title = path;
    node.src = new URL(path.split("/").map(encodeURIComponent).join("/"), info.previewUrl).href;
  }
  $("viewer").replaceChildren(node);
  $("viewer-name").textContent = path;
  tab("viewer");
  view("side");
}
$("viewer-close").onclick = () => {
  $("viewer").replaceChildren();
  tab("preview");
};
$("view-file").onclick = () => current && viewFile(current).catch(failed);

async function openFile(path, line, column) {
  if (SEEN.test(path)) return viewFile(path).catch(failed);
  $("view-file").hidden = !MARKDOWN.test(path) && !/\.svg$/i.test(path);
  try {
    if (!buffers.has(path)) {
      const { content, mark } = await api("read", { path });
      const { made, locked } = makeState(path, content);
      buffers.set(path, { state: made, locked, saved: content.replace(/\r\n?/g, "\n"), crlf: content.includes("\r\n"), mark, dirty: false });
    }
    show_buffer(path);
    tab("code");
    view("side");
    for (let folder = parentOf(path); folder; folder = parentOf(folder)) openFolders.add(folder);
    drawTree();
    if (line) {
      const doc = editor.state.doc;
      const at = doc.line(Math.min(line, doc.lines));
      const position = Math.min(at.from + (column || 1) - 1, at.to);
      editor.dispatch({ selection: { anchor: position }, scrollIntoView: true });
    }
    editor.focus();
    checkSoon(path, 0);
    openIntel(path);
  } catch (error) {
    failed(error);
  }
}

// The editor holds one state at a time; the others wait with their history.
function keepState() {
  if (editor && current && buffers.has(current)) buffers.get(current).state = editor.state;
}

function show_buffer(path) {
  keepState();
  current = path;
  ensureEditor().setState(buffers.get(path).state);
  editor.dispatch({ effects: TL.lockEffect(buffers.get(path).locked, busyNow) });
  drawFileTabs();
}

function drawFileTabs() {
  const bar = $("file-tabs");
  bar.replaceChildren();
  for (const [path, buffer] of buffers) {
    const item = element("div", "file-tab" + (path === current ? " on" : ""));
    item.title = path;
    const name = element("button", "", nameOf(path) + (buffer.dirty ? " ●" : ""));
    name.type = "button";
    name.onclick = () => {
      show_buffer(path);
      drawTree();
      checkSoon(path, 0);
      openIntel(path);
    };
    item.append(name, rowButton("close", "close", () => closeFile(path)));
    bar.append(item);
  }
  $("editor-empty").hidden = buffers.size > 0;
  $("editor-box").hidden = buffers.size === 0;
  $("save").disabled = busyNow || !current || !buffers.get(current)?.dirty;
  $("editor-note").textContent = busyNow ? t("agentWorking") : "";
}

async function closeFile(path, force) {
  const buffer = buffers.get(path);
  if (!buffer) return;
  if (!force && buffer.dirty && !(await ask(t("discardSure"), path, t("close"), t("discard")))) return;
  buffers.delete(path);
  fileErrors.delete(path);
  if (current === path) {
    current = null;
    const next = [...buffers.keys()].pop();
    if (next) show_buffer(next);
  }
  drawFileTabs();
  drawTree();
  drawProblems();
}

let saving = false;
async function save() {
  if (saving) return;
  saving = true;
  try {
    await saveCurrent();
  } finally {
    saving = false;
  }
}

async function saveCurrent() {
  const path = current;
  const buffer = buffers.get(path);
  if (!buffer || busyNow) return;
  keepState();
  const text = editor.state.doc.toString();
  const content = buffer.crlf ? text.replace(/\n/g, "\r\n") : text;
  try {
    let answer = await api("write", { path, content, mark: buffer.mark });
    if (answer.conflict) {
      if (!(await ask(t("changedElsewhere"), path, t("save"), t("overwrite")))) return;
      answer = await api("write", { path, content });
    }
    Object.assign(buffer, { saved: text, mark: answer.mark, dirty: false });
    drawFileTabs();
    if (!info.dev.url) reloadPreview();
    loadProblems();
    toolsStale();
  } catch (error) {
    failed(error);
  }
}

/* After the agent, undo or the terminal: show what is on disk now. */
async function reloadBuffers() {
  for (const [path, buffer] of [...buffers]) {
    if (buffer.dirty) continue;
    try {
      const { content, mark } = await api("read", { path });
      if (mark === buffer.mark) continue;
      const { made, locked } = makeState(path, content);
      Object.assign(buffer, { state: made, locked, mark, saved: content.replace(/\r\n?/g, "\n"), crlf: content.includes("\r\n") });
      if (path === current) {
        editor.setState(made);
        checkSoon(path, 0);
      }
    } catch {
      closeFile(path, true);
    }
  }
}

// Renames the name at the cursor wherever the language server knows it.
async function renameSymbol() {
  if (!editor || !current || busyNow) return;
  const head = editor.state.selection.main.head;
  const range = editor.state.wordAt(head);
  if (!range) return intelNote(t("renameWhere"));
  const word = editor.state.sliceDoc(range.from, range.to);
  if ([...buffers.values()].some((b) => b.dirty)) return intelNote(t("saveFirst"));
  const name = await askName(t("renameSymbol") + ": " + word, word);
  if (!name || name === word) return;
  const line = editor.state.doc.lineAt(head);
  intelNote(t("loading"));
  try {
    const answer = await api("intel/rename", { path: current, content: editor.state.doc.toString(), line: line.number - 1, column: head - line.from, word, newName: name });
    if (answer.unsupported) {
      // Looking through the text is all that can be done without a server.
      intelNote(t("renameBySearch"));
      searchFor(word, { word: true, case: true });
      $("replace-text").value = name;
      return;
    }
    await reloadBuffers();
    await refresh();
    loadProblems();
    intelNote(answer.files.length ? t("renamed") + answer.files.length.toLocaleString(lang) : t("renameWhere"));
  } catch (error) {
    intelNote(error.message);
  }
}
$("rename-symbol").onclick = renameSymbol;
$("editor").addEventListener(
  "keydown",
  (e) => {
    if (e.key !== "F2") return;
    e.preventDefault();
    renameSymbol();
  },
  true,
);

function editorBusy(busy) {
  if (busy === busyNow) return;
  busyNow = busy;
  if (editor && current) editor.dispatch({ effects: TL.lockEffect(buffers.get(current).locked, busy) });
  drawFileTabs();
}

function forgetProject() {
  buffers.clear();
  fileErrors.clear();
  serverFor.clear();
  refused.clear();
  trail.length = 0;
  intelNote("");
  forgetTools();
  openFolders.clear();
  rootOpen = true;
  projectProblems = [];
  serverProblems = [];
  consoleLines = [];
  current = null;
  drawFileTabs();
  drawProblems();
  drawConsole();
  closeTerminals();
}

/* Problems */

// The program's own words are English; the page says these in its language.
function said(message) {
  if (message.startsWith("this does not read as code")) return t("syntaxError");
  const missing = message.match(/^`(.*)` is missing here$/);
  return missing ? t("missingHere").replace("$", missing[1]) : message;
}

const fileErrors = new Map(); // path -> [{line, column, message}]
let projectProblems = [];
let serverProblems = [];
let checkTimer = 0;

function checkSoon(path, wait = 400) {
  clearTimeout(checkTimer);
  checkTimer = setTimeout(() => checkBuffer(path), wait);
}

async function checkBuffer(path) {
  if (path !== current || !editor) return;
  const state = editor.state;
  let errors;
  try {
    if (/\.(html?|css)$/i.test(path)) {
      errors = TL.grammarErrors(state).map((e) => ({ ...e, message: t("syntaxError") }));
    } else {
      errors = (await api("check", { path, content: state.doc.toString() })).errors;
    }
  } catch {
    return;
  }
  // The person typed on while we asked.
  if (path !== current || editor.state.doc !== state.doc) return;
  showErrors(path, state, errors);
  // Then what the language server knows: wrong names, wrong types.
  if (errors.length || !serverFor.has(path)) return;
  let found;
  try {
    found = (await api("intel/diagnostics", { path, content: state.doc.toString() })).diagnostics;
  } catch {
    return;
  }
  if (found && path === current && editor.state.doc === state.doc) showErrors(path, editor.state, found);
}

function showErrors(path, state, errors) {
  fileErrors.set(path, errors);
  const doc = state.doc;
  const place = (line, column) => {
    const at = doc.line(Math.min(Math.max(line, 1), doc.lines));
    return Math.min(at.from + column - 1, at.to);
  };
  const marks = errors.map((e) => {
    const from = place(e.line, e.column);
    const to = Math.max(from, place(e.end_line || e.line, e.end_column || e.column + 1));
    return { from, to, severity: e.warning ? "warning" : "error", message: said(e.message) };
  });
  editor.dispatch(TL.setDiagnostics(state, marks));
  drawProblems();
}

async function loadProblems() {
  if (!info.project) return;
  try {
    projectProblems = (await api("problems")).problems;
    drawProblems();
  } catch (error) {
    failed(error);
  }
}

function allProblems() {
  const out = [];
  for (const [path, errors] of fileErrors) {
    for (const e of errors) out.push({ path, line: e.line, column: e.column, message: e.message, warning: e.warning });
  }
  return out.concat(serverProblems, projectProblems);
}

function problemRow(problem) {
  const row = element("button", "line " + (problem.warning ? "warn" : "error"));
  row.type = "button";
  const where = element("bdi", "where", problem.path + ":" + problem.line);
  where.dir = "ltr";
  const what = element("bdi", "", said(problem.message));
  what.dir = "auto";
  row.append(where, what);
  row.onclick = () => openFile(problem.path, problem.line, problem.column);
  return row;
}

function drawProblems() {
  const list = allProblems();
  $("problem-count").hidden = !list.length;
  $("problem-count").textContent = list.length.toLocaleString(lang);
  $("problem-list").replaceChildren(...(list.length ? list.map(problemRow) : [element("p", "hint", t("noProblems"))]));
  $("fix-problems").hidden = !list.length;
}

async function checkWithServer() {
  const path = current;
  if (!path) return;
  if (buffers.get(path).dirty) await save();
  $("editor-note").textContent = t("loading");
  try {
    let answer = await api("diagnose", { path });
    if (answer.confirm) {
      if (!(await ask(t("confirmRun"), answer.confirm))) return;
      answer = await api("diagnose", { path, confirmed: true });
    }
    if (answer.none) return showPanel("problems");
    if (answer.install) {
      $("editor-note").textContent = "";
      await ask(t("serverMissing"), answer.install, t("fullCheck"), t("close"));
      return;
    }
    serverProblems = answer.text.split("\n").flatMap((line) => {
      const found = line.match(/^(.*?):(\d+):(\d+): (.*)$/);
      return found ? [{ path: found[1], line: +found[2], column: +found[3], message: found[4] }] : [];
    });
    drawProblems();
    showPanel("problems");
  } catch (error) {
    failed(error);
  } finally {
    drawFileTabs();
  }
}

/* What the app in the preview prints */

let consoleLines = [];

addEventListener("message", (e) => {
  if (e.source !== $("preview").contentWindow || !e.data || e.data.tl !== "console") return;
  const { level, text, where } = e.data;
  if (level === "load") consoleLines = [];
  else if (consoleLines.length < 500) consoleLines.push({ level: String(level), text: String(text), where: String(where) });
  drawConsole();
});

function drawConsole() {
  const errors = consoleLines.filter((l) => l.level === "error").length;
  $("console-count").hidden = !errors;
  $("console-count").textContent = errors.toLocaleString(lang);
  $("fix-console").hidden = !errors;
  const rows = consoleLines.map((line) => {
    const row = element("button", "line " + (line.level === "error" ? "error" : line.level === "warn" ? "warn" : ""));
    row.type = "button";
    if (line.where) {
      const where = element("bdi", "where", line.where);
      where.dir = "ltr";
      row.append(where);
    }
    const text = element("bdi", "", line.text);
    text.dir = "auto";
    row.append(text);
    const place = line.where.match(/^([^?:]*)(?:\?[^:]*)?:(\d+):(\d+)$/);
    if (place) row.onclick = () => openFile(place[1] || "index.html", +place[2], +place[3]);
    return row;
  });
  $("console-list").replaceChildren(...(rows.length ? rows : [element("p", "hint", t("noConsole"))]));
}

function askAgentToFix(lines) {
  $("task").value = t("fixThese") + "\n" + lines.slice(0, 20).join("\n");
  view("chat");
  $("composer").requestSubmit();
}

/* The panel under the work area */

function showPanel(name) {
  $("panel").hidden = !name;
  $("panel-splitter").hidden = !name;
  document.querySelectorAll("[data-panel]").forEach((b) => b.classList.toggle("on", b.dataset.panel === name));
  $("panel-toggle").classList.toggle("on", !!name);
  if (!name) return;
  for (const other of ["terminal", "console", "problems"]) $(other + "-view").hidden = other !== name;
  if (name === "terminal") showTerminal();
  if (name === "problems") loadProblems();
}

/* Terminals */

const terminals = []; // {id, term, fit, box, after, reading, writing, ended}
let shown = null;

function terminalTheme() {
  const css = getComputedStyle(document.documentElement);
  const color = (name) => css.getPropertyValue(name).trim();
  return {
    background: color("--surface"),
    foreground: color("--text"),
    cursor: color("--text"),
    selectionBackground: color("--tint"),
  };
}

async function newTerminal() {
  if (!info.project) return openProjects();
  const box = element("div", "term");
  box.dir = "ltr";
  $("terminal-boxes").append(box);
  const term = new TL.Terminal({
    fontFamily: 'ui-monospace, "Cascadia Code", Consolas, monospace',
    fontSize: 13,
    theme: terminalTheme(),
    scrollback: 3000,
  });
  const fit = new TL.FitAddon();
  term.loadAddon(fit);
  term.open(box);
  const one = { term, fit, box, after: 0, writing: Promise.resolve(), ended: false };
  for (const other of terminals) other.box.hidden = true;
  fit.fit();
  try {
    one.id = (await api("term/open", { cols: term.cols, rows: term.rows })).id;
  } catch (error) {
    term.dispose();
    box.remove();
    return failed(error);
  }
  terminals.push(one);
  // One request at a time keeps what is typed in order.
  let waiting = "";
  term.onData((data) => {
    const idle = !waiting;
    waiting += data;
    if (!idle) return;
    one.writing = one.writing.then(() => {
      const typed = waiting;
      waiting = "";
      return api("term/write", { id: one.id, data: typed }).catch(() => {});
    });
  });
  term.onResize(({ cols, rows }) => api("term/resize", { id: one.id, cols, rows }).catch(() => {}));
  choose(one);
}

function choose(one) {
  if (shown && shown !== one) shown.reading?.abort();
  shown = one;
  for (const other of terminals) other.box.hidden = other !== one;
  drawTerminalTabs();
  one.fit.fit();
  one.term.focus();
  follow_terminal(one);
}

// Only the terminal on screen is read; the others keep their output meanwhile.
async function follow_terminal(one) {
  one.reading?.abort();
  const reading = new AbortController();
  one.reading = reading;
  while (!reading.signal.aborted && !one.ended) {
    try {
      const response = await fetch("api/term/read", {
        method: "POST",
        headers: { "X-TL-Token": token },
        body: JSON.stringify({ id: one.id, after: one.after }),
        signal: reading.signal,
      });
      if (!response.ok) break;
      const news = await response.json();
      if (reading.signal.aborted) break;
      one.after = news.next;
      if (news.data) one.term.write(news.data);
      if (news.ended) {
        one.ended = true;
        one.term.write("\r\n" + t("shellEnded") + "\r\n");
      }
    } catch {
      break;
    }
  }
}

function closeTerminal(one) {
  one.reading?.abort();
  api("term/close", { id: one.id }).catch(() => {});
  one.term.dispose();
  one.box.remove();
  terminals.splice(terminals.indexOf(one), 1);
  if (shown === one) {
    shown = null;
    if (terminals.length) choose(terminals[terminals.length - 1]);
  }
  drawTerminalTabs();
}

function closeTerminals() {
  while (terminals.length) closeTerminal(terminals[0]);
  if (!$("panel").hidden && !$("terminal-view").hidden) showPanel("");
}

function drawTerminalTabs() {
  $("terminal-tabs").replaceChildren(
    ...terminals.map((one, index) => {
      const item = element("div", "file-tab" + (one === shown ? " on" : ""));
      const name = element("button", "", t("terminal") + " " + (index + 1).toLocaleString(lang));
      name.type = "button";
      name.onclick = () => choose(one);
      item.append(name, rowButton("close", "close", () => closeTerminal(one)));
      return item;
    }),
  );
}

function showTerminal() {
  if (shown) {
    shown.fit.fit();
    shown.term.focus();
  } else {
    newTerminal();
  }
}

function redrawIde() {
  drawFileTabs();
  drawTerminalTabs();
  drawProblems();
  drawConsole();
  drawTree();
}

function themeTerminals() {
  for (const one of terminals) one.term.options.theme = terminalTheme();
}

new ResizeObserver(() => {
  if (shown && !shown.box.hidden && shown.box.clientHeight) shown.fit.fit();
}).observe($("terminal-boxes"));

/* Choosing a folder */

async function chooseFolder() {
  try {
    const answer = await api("pick");
    if (answer.browse) return browse("");
    if (answer.opened) {
      $("projects").close();
      await refresh();
      reloadPreview();
    }
  } catch (error) {
    $("project-note").textContent = error.message;
  }
}

let browsing = "";
async function browse(path) {
  try {
    const answer = await api("folders", { path });
    browsing = answer.path;
    $("browse-path").textContent = answer.path;
    const row = (label, target) => {
      const button = element("button", "btn secondary", label);
      button.type = "button";
      button.dir = "ltr";
      button.onclick = () => browse(target);
      return button;
    };
    $("browse-list").replaceChildren(
      ...(answer.parent ? [row("⬑ ..", answer.parent)] : []),
      ...answer.drives.map((d) => row(d, d)),
      ...answer.dirs.map((d) => row(d.name, d.path)),
    );
    $("browse-note").textContent = "";
    if (!$("browse").open) $("browse").showModal();
  } catch (error) {
    $("browse-note").textContent = error.message;
  }
}

/* Dragging the borders */

function splitter(handle, apply) {
  handle.onpointerdown = (start) => {
    handle.setPointerCapture(start.pointerId);
    // The preview frame would swallow the moves.
    document.body.classList.add("dragging");
    handle.onpointermove = (e) => apply(e);
    handle.onpointerup = () => {
      handle.onpointermove = null;
      document.body.classList.remove("dragging");
    };
  };
}

splitter($("chat-splitter"), (e) => {
  const fromStart = document.documentElement.dir === "rtl" ? innerWidth - e.clientX : e.clientX;
  const width = Math.min(Math.max(fromStart, 280), innerWidth - 420);
  document.querySelector("main").style.setProperty("--chat", width + "px");
});
splitter($("panel-splitter"), (e) => {
  const bottom = $("side").getBoundingClientRect().bottom;
  const height = Math.min(Math.max(bottom - e.clientY, 100), $("side").clientHeight - 160);
  $("panel").style.height = height + "px";
});

/* Wiring */

$("tab-code").onclick = () => tab("code");
// The project's tree stays beside every tab until the person puts it away.
$("work").classList.toggle("no-tree", localStorage.getItem("tl-tree") === "off");
$("tree-toggle").onclick = () => {
  const off = $("work").classList.toggle("no-tree");
  localStorage.setItem("tl-tree", off ? "off" : "on");
};
$("new-file").onclick = () => newEntry(false);
$("new-folder").onclick = () => newEntry(true);
$("refresh-files").onclick = () => {
  loadFiles();
  reloadBuffers();
};
$("save").onclick = save;
$("find").onclick = () => editor && TL.openSearchPanel(editor);
$("full-check").onclick = checkWithServer;
$("panel-toggle").onclick = () => showPanel($("panel").hidden ? "terminal" : "");
$("panel-close").onclick = () => showPanel("");
document.querySelectorAll("[data-panel]").forEach((b) => (b.onclick = () => showPanel(b.dataset.panel)));
$("new-terminal").onclick = newTerminal;
$("chat-toggle").onclick = () => document.querySelector("main").classList.toggle("no-chat");
$("devtools").onclick = () => api("devtools").catch(failed);
$("fix-console").onclick = () =>
  askAgentToFix(consoleLines.filter((l) => l.level === "error").map((l) => (l.where ? l.where + " " : "") + l.text));
$("fix-problems").onclick = () => askAgentToFix(allProblems().map((p) => p.path + ":" + p.line + " " + p.message));
$("choose-folder").onclick = chooseFolder;
$("browse-open").onclick = async () => {
  try {
    await api("project", { path: browsing });
    $("browse").close();
    $("projects").close();
    await refresh();
    reloadPreview();
  } catch (error) {
    $("browse-note").textContent = error.message;
  }
};
addEventListener("keydown", (e) => {
  // The editor handles its own; this is for Ctrl+S elsewhere on the page.
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s" && !e.defaultPrevented) {
    e.preventDefault();
    save();
  }
});
addEventListener("beforeunload", (e) => {
  if ([...buffers.values()].some((b) => b.dirty)) e.preventDefault();
});
drawFileTabs();
drawProblems();
drawConsole();
