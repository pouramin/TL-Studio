"use strict";
// Several conversations about one project, and files handed over with a
// message. Uses what app.js declares.

let attached = [];

function drawChats() {
  const chats = (info && info.project && info.chats) || [];
  $("chats").hidden = !info || !info.project;
  const known = chats.some((c) => c.id === info.chat);
  const list = known ? chats : [{ id: info.chat, title: "" }, ...chats];
  $("chat-list").replaceChildren(
    ...list.map((chat) => {
      const option = element("option", "", chat.title || t("newChat"));
      option.value = chat.id;
      return option;
    }),
  );
  $("chat-list").value = info.chat;
  $("chat-delete").disabled = !known || info.busy;
  $("chat-new").disabled = !known || info.busy;
  $("chat-list").disabled = info.busy;
}

async function toChat(body) {
  try {
    await api("chat", body);
    await refresh();
  } catch (error) {
    failed(error);
  }
}

function drawAttached() {
  $("attached").replaceChildren(
    ...attached.map((path) => {
      const chip = element("button", "chip", path + " ✕");
      chip.type = "button";
      chip.dir = "ltr";
      chip.title = t("detach");
      chip.onclick = () => {
        attached = attached.filter((p) => p !== path);
        drawAttached();
      };
      return chip;
    }),
  );
}

// The message, naming the files that go with it.
const withAttached = (text) => (attached.length ? text + "\n\n" + t("attachedFiles") + " " + attached.join(", ") : text);

async function attach(files) {
  for (const file of files) {
    if (file.size > 3_000_000) {
      failed(new Error(file.name + ": " + t("tooBig")));
      continue;
    }
    const url = await new Promise((done, fail) => {
      const reader = new FileReader();
      reader.onload = () => done(reader.result);
      reader.onerror = () => fail(reader.error);
      reader.readAsDataURL(file);
    });
    try {
      const { path } = await api("attach", { name: file.name, data: url.slice(url.indexOf(",") + 1) });
      attached.push(path);
      drawAttached();
    } catch (error) {
      failed(error);
    }
  }
  await loadFiles();
}

$("chat-list").onchange = () => toChat({ id: $("chat-list").value });
$("chat-new").onclick = () => toChat({});
$("chat-delete").onclick = async () => {
  const title = $("chat-list").selectedOptions[0]?.textContent || "";
  if (await ask(t("deleteChatSure"), title, t("deleteChat"), t("deleteChat"))) toChat({ delete: info.chat });
};
$("attach").onclick = () => {
  if (!info.project) return openProjects();
  $("attach-input").click();
};
$("attach-input").onchange = async () => {
  await attach([...$("attach-input").files]);
  $("attach-input").value = "";
};
// A file can be dropped on the message, and a picture pasted into it.
$("composer").ondragover = (e) => e.preventDefault();
$("composer").ondrop = (e) => {
  e.preventDefault();
  if (info.project) attach([...e.dataTransfer.files]);
};
$("task").addEventListener("paste", (e) => {
  const files = [...(e.clipboardData?.files || [])];
  if (!files.length || !info.project) return;
  e.preventDefault();
  attach(files);
});

/* The outside tools the agent can ask for */

async function tools(body) {
  $("tool-note").textContent = "";
  let list;
  let offered;
  try {
    ({ tools: list, catalog: offered } = await api("tools", body));
  } catch (error) {
    $("tool-note").textContent = error.message;
    return false;
  }
  $("tool-list").replaceChildren(
    ...list.map((tool) => {
      const card = element("div", "card offer");
      const head = element("div", "row");
      const check = element("input");
      check.type = "checkbox";
      check.checked = tool.on;
      const label = element("label", "check-row");
      label.append(check, element("bdi", "", tool.name));
      head.append(label, element("span", "grow"));
      if (!tool.installed) head.append(element("span", "hint bad", t("notInstalled")));
      if (tool.on && tool.installed) head.append(testButton(tool.name));
      check.onchange = () => tools(check.checked ? { on: tool.name } : { off: tool.name });
      // A built-in one can only be turned off; one's own is taken away.
      if (!tool.builtin) {
        check.disabled = true;
        const remove = element("button", "btn ghost small", t("detach"));
        remove.type = "button";
        remove.onclick = () => tools({ remove: tool.name });
        head.append(remove);
      }
      card.append(head);
      const about = element("p", "hint", tool.description);
      about.dir = "auto";
      card.append(about);
      if (tool.command) {
        const command = element("p", "hint offer-models", tool.command);
        command.dir = "ltr";
        card.append(command);
      }
      if (tool.env?.length) {
        const names = element("p", "hint", tool.env.join(", "));
        names.dir = "ltr";
        card.append(names);
      }
      return card;
    }),
  );
  $("tool-catalog").replaceChildren(
    ...offered
      .filter((entry) => !list.some((tool) => tool.name === entry.name))
      .map((entry) => {
        const button = element("button", "btn secondary small grow", t("addFromList") + " " + entry.name);
        button.type = "button";
        button.title = entry.command + "\n" + entry.url;
        button.onclick = () => tools({ add: entry });
        return button;
      }),
  );
  return true;
}

// Starts the server once; a first start may download it.
function testButton(name) {
  const button = element("button", "btn ghost small", t("testTool"));
  button.type = "button";
  button.onclick = async () => {
    button.disabled = true;
    $("tool-note").textContent = t("testing");
    try {
      const { tested } = await api("tools", { test: name });
      $("tool-note").textContent = name + ": " + t("toolWorks") + " " + tested.tools.join(", ");
    } catch (error) {
      $("tool-note").textContent = name + ": " + error.message;
    }
    button.disabled = false;
  };
  return button;
}

$("tools-button").onclick = () => {
  $("settings").close();
  $("agent-tools").showModal();
  tools({});
};
$("tool-add").onsubmit = async (e) => {
  e.preventDefault();
  if (await tools({ add: { name: $("tool-name").value, command: $("tool-command").value, description: $("tool-about").value, env: $("tool-env").value } })) e.target.reset();
};
