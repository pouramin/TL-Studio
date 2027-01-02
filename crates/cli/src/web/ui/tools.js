"use strict";
// Searching the whole project and working with Git. Uses what app.js and
// ide.js declare.

function showSide(name) {
  document.querySelectorAll("[data-side]").forEach((b) => b.classList.toggle("on", b.dataset.side === name));
  for (const other of ["files", "search", "git"]) $(other + "-view").hidden = other !== name;
  if (name === "search") $("search-text").select();
  if (name === "git") loadGit();
}

/* Search and replace */

let found = [];

const searchHow = () => ({
  query: $("search-text").value,
  case: $("search-case").checked,
  word: $("search-word").checked,
  regex: $("search-regex").checked,
});

async function search() {
  const how = searchHow();
  found = [];
  $("replace-all").disabled = true;
  $("search-list").replaceChildren();
  $("search-note").textContent = "";
  if (!how.query || !info.project) return;
  try {
    const answer = await api("search", how);
    found = answer.found;
    drawFound(answer.truncated, how);
  } catch (error) {
    $("search-note").textContent = error.message;
  }
}

function searchFor(query, options) {
  tab("code");
  view("side");
  $("search-text").value = query;
  $("search-word").checked = !!options.word;
  $("search-case").checked = !!options.case;
  $("search-regex").checked = false;
  showSide("search");
  search();
}

function drawFound(truncated, how) {
  const byFile = new Map();
  for (const hit of found) {
    if (!byFile.has(hit.path)) byFile.set(hit.path, []);
    byFile.get(hit.path).push(hit);
  }
  const count = (n) => n.toLocaleString(lang);
  $("search-note").textContent = found.length
    ? t("foundCount").replace("$1", count(found.length)).replace("$2", count(byFile.size)) + (truncated ? " " + t("foundCut") : "")
    : t("foundNone");
  // A cut list would leave files out of a replacement without saying so.
  $("replace-all").disabled = !found.length || truncated;
  const groups = [...byFile].map(([path, hits]) => {
    const group = element("details", "found-file");
    group.open = true;
    const head = element("summary");
    head.append(element("bdi", "", path), element("span", "badge", count(hits.length)));
    group.append(head);
    for (const hit of hits) {
      const row = element("button", "found");
      row.type = "button";
      row.title = path + ":" + hit.line;
      const text = element("bdi", "", hit.before.trimStart());
      text.append(element("mark", "", hit.match), hit.after);
      row.append(element("span", "where", String(hit.line)), text);
      row.onclick = () => jump(path, hit.line, hit.column);
      group.append(row);
    }
    return group;
  });
  $("search-list").replaceChildren(...groups);
}

async function replaceAll() {
  const paths = [...new Set(found.map((f) => f.path))];
  const how = searchHow();
  const text = $("replace-text").value;
  if ([...buffers].some(([path, b]) => b.dirty && paths.includes(path))) {
    $("search-note").textContent = t("saveFirst");
    return;
  }
  const question = t("replaceSure").replace("$1", found.length.toLocaleString(lang)).replace("$2", paths.length.toLocaleString(lang));
  if (!(await ask(question, how.query + " → " + text, t("replaceAll"), t("replaceAll")))) return;
  try {
    const { count } = await api("replace", { ...how, with: text, paths });
    await reloadBuffers();
    await refresh();
    if (!info.dev.url) reloadPreview();
    await search();
    $("search-note").textContent = t("replaced").replace("$", count.toLocaleString(lang));
  } catch (error) {
    $("search-note").textContent = error.message;
  }
}

/* Git */

let git = null;
let gitBusy = false;

async function loadGit() {
  if (!info || !info.project) return;
  try {
    git = await api("git/status");
  } catch (error) {
    $("git-note").textContent = error.message;
    return;
  }
  drawGit();
}

const gitButton = (name, title, action) => rowButton(name, title, () => action());

function fileRow(file, staged) {
  const code = staged ? file.index : file.work === " " ? file.index : file.work;
  const untracked = file.index === "?";
  const row = element("div", "node");
  row.tabIndex = 0;
  row.title = file.from ? file.from + " → " + file.path : file.path;
  const letter = element("span", "code-letter " + (code === "D" ? "bad" : code === "?" || code === "A" ? "good" : "warn"), untracked ? "U" : code);
  row.append(letter, element("span", "label", file.path));
  if (file.conflict) {
    letter.className = "code-letter bad";
    const pick = (label, side) => {
      const button = element("button", "btn ghost small", t(label));
      button.type = "button";
      button.onclick = async (e) => {
        e.stopPropagation();
        if (await gitDo("resolve", { paths: [file.path], side })) await filesChanged();
      };
      return button;
    };
    const help = element("button", "btn ghost small", t("askAgent"));
    help.type = "button";
    help.onclick = (e) => {
      e.stopPropagation();
      $("task").value = t("resolveTask") + " " + file.path;
      view("chat");
      $("task").focus();
    };
    row.classList.add("conflict");
    row.append(pick("keepMine", "mine"), pick("keepTheirs", "theirs"), help, pick("resolved", "done"));
  } else if (staged) {
    row.append(gitButton("minus", "unstage", () => gitDo("unstage", { paths: [file.path] })));
  } else {
    row.append(
      gitButton("undo", "discardChange", () => discard(file, untracked)),
      gitButton("plus", "stage", () => gitDo("stage", { paths: [file.path] })),
    );
  }
  row.onclick = () =>
    showDiff(file.path, () =>
      file.secret ? Promise.resolve({ diff: t("secretFile") }) : api("git/diff", { paths: [file.path], staged, untracked }),
    );
  row.onkeydown = (e) => e.key === "Enter" && row.click();
  return row;
}

function drawGit() {
  const ready = !!git.repository;
  $("git-none").hidden = ready;
  $("git-body").hidden = !ready;
  $("git-init").hidden = !!git.missing;
  $("git-none-text").textContent = git.missing ? t("gitMissing") : t("gitNone");
  const changed = ready ? git.files.length : 0;
  $("git-count").hidden = !changed;
  $("git-count").textContent = changed.toLocaleString(lang);
  if (!ready) return;

  const branches = git.branches.length ? git.branches : [git.branch];
  $("git-branch").replaceChildren(
    ...branches.map((name) => {
      const option = element("option", "", name);
      option.value = name;
      return option;
    }),
  );
  $("git-branch").value = git.branch;
  $("git-remote").querySelectorAll("[data-remote]").forEach((b) => (b.hidden = !git.remote));
  const conflicts = git.files.filter((f) => f.conflict);
  const staged = git.files.filter((f) => !f.conflict && f.index !== " " && f.index !== "?");
  const unstaged = git.files.filter((f) => !f.conflict && f.work !== " ");
  const section = (title, files, isStaged, action) => {
    if (!files.length) return [];
    const head = element("div", "tool-row");
    const all = element("button", "btn ghost small", t(isStaged ? "unstageAll" : "stageAll"));
    all.type = "button";
    all.onclick = () => gitDo(action, { paths: files.map((f) => f.path) });
    head.append(element("strong", "", t(title)), element("span", "grow"), all);
    return [head, ...files.map((f) => fileRow(f, isStaged))];
  };
  const lists = [...section("staged", staged, true, "unstage"), ...section("unstaged", unstaged, false, "stage")];
  if (git.merging) {
    const head = element("div", "card warn merge");
    head.append(element("p", "", t(conflicts.length ? "mergeConflicts" : "mergeReady")));
    const abort = element("button", "btn secondary small", t("mergeAbort"));
    abort.type = "button";
    abort.onclick = async () => {
      if (await gitDo("merge_abort")) await filesChanged();
    };
    head.append(abort, ...conflicts.map((f) => fileRow(f, false)));
    lists.unshift(head);
    if (!conflicts.length && !$("git-message").value) $("git-message").value = "Merge";
  }
  $("git-files").replaceChildren(...(lists.length ? lists : [element("p", "hint", t("clean"))]));
  $("git-commit").disabled = conflicts.length > 0 || (!git.files.length && !git.merging);
  $("git-log").replaceChildren(
    ...git.log.map((commit) => {
      const row = element("button", "commit");
      row.type = "button";
      const subject = element("bdi", "", commit.subject);
      subject.dir = "auto";
      row.append(subject, element("small", "", commit.id + " · " + commit.author + " · " + commit.when));
      row.onclick = () => showDiff(commit.subject, () => api("git/show", { id: commit.id }));
      return row;
    }),
  );
}

async function gitDo(action, body = {}) {
  if (gitBusy) return null;
  gitBusy = true;
  $("git-note").textContent = t("loading");
  let answer = null;
  let note = "";
  try {
    answer = await api("git/" + action, body);
  } catch (error) {
    note = error.message;
  }
  gitBusy = false;
  await loadGit();
  $("git-note").textContent = note;
  return answer;
}

// Branch switches, pulls and discards change the files under the editor.
async function filesChanged() {
  await loadFiles();
  await reloadBuffers();
  await refresh();
  loadProblems();
  if (!info.dev.url) reloadPreview();
}

async function discard(file, untracked) {
  const question = t(untracked ? "discardNewSure" : "discardChangeSure");
  if (!(await ask(question, file.path, t("discardChange"), t("discardChange")))) return;
  if (await gitDo("discard", { paths: [file.path], untracked })) await filesChanged();
}

const unsaved = () => [...buffers.values()].some((b) => b.dirty);

async function commit() {
  if (unsaved() && !(await ask(t("commitUnsaved"), "", t("commit"), t("commit")))) return;
  const message = $("git-message").value.trim();
  if (!message) {
    $("git-note").textContent = t("commitHold");
    return;
  }
  // With nothing chosen, everything is committed.
  if (!git.files.some((f) => f.index !== " " && f.index !== "?")) {
    if (!(await gitDo("stage", { paths: git.files.map((f) => f.path) }))) return;
  }
  let answer = await gitDo("commit", { message });
  if (answer?.identity) {
    const who = await askWho();
    if (!who || !(await gitDo("identity", who))) return;
    answer = await gitDo("commit", { message });
  }
  if (answer && !answer.identity) {
    $("git-message").value = "";
    $("git-note").textContent = t("committed");
  }
}

function askWho() {
  $("who").returnValue = "";
  $("who").showModal();
  return new Promise((done) => {
    $("who").onclose = () => done($("who").returnValue === "ok" ? { name: $("who-name").value, email: $("who-email").value } : null);
  });
}

async function showDiff(title, load) {
  try {
    const { diff } = await load();
    $("diff-title").textContent = title;
    $("diff-text").replaceChildren(
      ...(diff || t("noDiff")).split("\n").map((line) => {
        const kind = line.startsWith("+") && !line.startsWith("+++") ? "add" : line.startsWith("-") && !line.startsWith("---") ? "remove" : "";
        return element("span", kind, line || " ");
      }),
    );
    $("diff").showModal();
  } catch (error) {
    failed(error);
  }
}

function showPlaces(name, places) {
  $("places-title").textContent = name;
  $("places-list").replaceChildren(
    ...places.map((place) => {
      const row = element("button", "line");
      row.type = "button";
      const where = element("bdi", "where", place.path + ":" + place.line);
      where.dir = "ltr";
      const text = element("bdi", "", place.text || "");
      text.dir = "ltr";
      row.append(where, text);
      row.onclick = () => {
        $("places").close();
        jump(place.path, place.line, place.column);
      };
      return row;
    }),
  );
  $("places").showModal();
}

function forgetTools() {
  git = null;
  found = [];
  $("search-list").replaceChildren();
  $("search-note").textContent = "";
  $("git-files").replaceChildren();
  $("git-log").replaceChildren();
  $("git-note").textContent = "";
  $("git-count").hidden = true;
  $("replace-all").disabled = true;
  showSide("files");
}

// The agent, the terminal and the editor all change what Git would say.
function toolsStale() {
  if (!$("git-view").hidden && !gitBusy) loadGit();
}

document.querySelectorAll("[data-side]").forEach((b) => (b.onclick = () => showSide(b.dataset.side)));
$("search-form").onsubmit = (e) => {
  e.preventDefault();
  search();
};
for (const id of ["search-case", "search-word", "search-regex"]) $(id).onchange = search;
$("search-text").oninput = () => ($("replace-all").disabled = true);
$("replace-all").onclick = replaceAll;
$("git-init").onclick = () => gitDo("init");
$("git-refresh").onclick = loadGit;
$("git-commit").onclick = commit;
$("git-new-branch").onclick = async () => {
  const branch = await askName(t("newBranch"));
  if (branch) gitDo("branch", { branch });
};
$("git-branch").onchange = async () => {
  if (unsaved()) {
    $("git-note").textContent = t("saveFirst");
    $("git-branch").value = git.branch;
    return;
  }
  if (await gitDo("switch", { branch: $("git-branch").value })) await filesChanged();
};
$("git-remote").querySelectorAll("[data-remote]").forEach((button) => {
  button.onclick = async () => {
    let answer = await gitDo(button.dataset.remote);
    if (answer && answer.diverged) {
      if (!(await ask(t("mergeSure"), "", t("pull"), t("merge")))) return;
      answer = await gitDo("merge");
      if (answer) await filesChanged();
    }
    if (answer) {
      if (button.dataset.remote === "pull") await filesChanged();
      $("git-note").textContent = t("gitDone");
    }
  };
});
addEventListener("keydown", (e) => {
  if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "f" && info?.project) {
    e.preventDefault();
    const chosen = editor?.state.sliceDoc(editor.state.selection.main.from, editor.state.selection.main.to) || "";
    tab("code");
    view("side");
    if (chosen && !chosen.includes("\n")) $("search-text").value = chosen;
    showSide("search");
  }
});
