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
