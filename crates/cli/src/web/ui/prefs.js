"use strict";
// Permissions and limits, names of chats, text size and the command palette.
// Uses what app.js and ide.js declare.

async function drawPermissions(remove) {
  const box = $("permission-list");
  if (!info || !info.project) return box.replaceChildren(element("p", "hint", t("noneAllowed")));
  const { commands } = await api("permissions", { remove });
  box.replaceChildren(
    ...commands.map((command) => {
      const row = element("div", "row");
      const text = element("code", "grow", command);
      text.dir = "ltr";
      const button = element("button", "btn ghost small", t("detach"));
      button.type = "button";
      button.onclick = () => drawPermissions(command).catch(failed);
      row.append(text, button);
      return row;
    }),
  );
  if (!commands.length) box.append(element("p", "hint", t("noneAllowed")));
}

$("limits-button").onclick = () => {
  $("settings").close();
  for (const name of ["turns", "tokens"]) $(name).value = info[name];
  $("limits").showModal();
  drawPermissions("").catch(failed);
};
for (const name of ["turns", "tokens"]) {
  $(name).onchange = async () => {
    await api("settings", { [name]: $(name).value }).catch(failed);
    await refresh().catch(failed);
  };
}

$("update-button").onclick = async () => {
  const note = $("update-note");
  note.textContent = t("loading");
  try {
    const { current, newer } = await api("update");
    note.textContent = newer ? "" : t("upToDate") + " " + current;
    if (newer) {
      const link = element("a", "", t("newVersion") + " " + newer.version);
      link.href = newer.url;
      link.target = "_blank";
      link.rel = "noopener noreferrer";
      note.append(link);
    }
  } catch (error) {
    note.textContent = error.message;
  }
};

/* Text size, kept by this browser */

function textSize(size) {
  document.documentElement.style.setProperty("--zoom", { small: "0.9", large: "1.15" }[size] || "1");
}
textSize(localStorage.getItem("tl-text"));
$("text-size").value = localStorage.getItem("tl-text") || "default";
$("text-size").onchange = () => {
  localStorage.setItem("tl-text", $("text-size").value);
  textSize($("text-size").value);
};

/* Naming a chat, and showing the project's folder */

$("chat-rename").onclick = async () => {
  const now = info.chats.find((c) => c.id === info.chat);
  const title = await askName(t("rename"), now?.title || "");
  if (title) await toChat({ id: info.chat, title });
};
const reveal = (path) => api("reveal", { path }).catch(failed);
$("reveal").onclick = () => reveal(current || "");

/* Everything by name: Ctrl+K */

function actions() {
  const press = (id) => () => $(id).click();
  const list = [
    [t("preview"), press("tab-preview")],
    [t("code"), press("tab-code")],
    [t("changes"), press("tab-changes")],
    [t("newChat"), press("chat-new")],
    [t("undo"), press("undo")],
    [t("redo"), press("redo")],
    [t("terminal"), () => showPanel("terminal")],
    [t("problems"), () => showPanel("problems")],
    [t("settings"), press("settings-button")],
    [t("projects"), press("project-button")],
    [t("reveal"), () => reveal("")],
  ];
  for (const file of files) if (!file.dir) list.push([file.path, () => openFile(file.path)]);
  return list;
}

function drawPalette() {
  const wanted = $("palette-input").value.trim().toLowerCase();
  const found = actions().filter(([name]) => name.toLowerCase().includes(wanted)).slice(0, 30);
  $("palette-list").replaceChildren(
    ...found.map(([name, run]) => {
      const button = element("button", "btn ghost", name);
      button.type = "button";
      button.dir = "auto";
      button.onclick = () => {
        $("palette").close();
        run();
      };
      return button;
    }),
  );
}

document.addEventListener(
  "keydown",
  (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== "k" || e.target.closest("#terminal-view")) return;
    e.preventDefault();
    if ($("palette").open) return $("palette").close();
    $("palette-input").value = "";
    drawPalette();
    $("palette").showModal();
  },
  true,
);
$("palette-input").oninput = drawPalette;
$("palette-form").onsubmit = (e) => {
  e.preventDefault();
  $("palette-list").querySelector("button")?.click();
};
