"use strict";
// Signing in with an account instead of a key. Uses what app.js declares.

const ACCOUNTS = { chatgpt: "ChatGPT (Codex)", "claude-account": "Claude (Claude Code)", openrouter: "OpenRouter", huggingface: "Hugging Face", "gemini-account": "Google Gemini" };
const PROGRAMS = ["chatgpt", "claude-account"];
let accountWatch = null;

async function accounts(body) {
  $("account-note").textContent = "";
  try {
    const answer = await api("accounts", body);
    drawAccounts(answer.accounts);
    return answer;
  } catch (error) {
    $("account-note").textContent = error.message;
    return null;
  }
}

function drawAccounts(list) {
  $("account-list").replaceChildren(
    ...list.map((account) => {
      const card = element("div", "card offer");
      const head = element("div", "row");
      head.append(element("bdi", "", ACCOUNTS[account.id]), element("span", "grow"));
      if (account.connected) head.append(element("span", "badge", t("connected")));
      const button = (label, action) => {
        const b = element("button", "btn ghost small", t(label));
        b.type = "button";
        b.onclick = action;
        head.append(b);
      };
      if (account.connected) button("signOut", () => accounts({ id: account.id, do: "logout" }).then(refresh));
      else button("signIn", () => signIn(account.id));
      if (PROGRAMS.includes(account.id)) button("checkSignIn", () => accounts({ id: account.id, do: "check" }).then(refresh));
      card.append(head);
      const about = t("about_" + account.id);
      if (about) card.append(element("p", "hint", about));
      if (account.id === "gemini-account" && !account.connected) {
        for (const [name, kind] of [["client", "text"], ["secret", "password"], ["project", "text"]]) {
          const input = element("input");
          input.id = "google-" + name;
          input.type = kind;
          input.dir = "ltr";
          input.autocomplete = "off";
          input.placeholder = t("google_" + name);
          card.append(input);
        }
      }
      return card;
    }),
  );
}

async function signIn(id) {
  const body = { id, do: "login" };
  if (id === "gemini-account") for (const name of ["client", "secret", "project"]) body[name] = $("google-" + name).value;
  const answer = await accounts(body);
  if (!answer) return;
  // The link stays on screen too, in case the browser holds the new tab back.
  if (answer.url) {
    window.open(answer.url, "_blank", "noopener");
    const link = element("a", "", t("openSignIn"));
    link.href = answer.url;
    link.target = "_blank";
    link.rel = "noopener noreferrer";
    $("account-note").replaceChildren(link);
  } else {
    $("account-note").textContent = t("finishInBrowser");
  }
  watchAccounts(id);
}

// Until the browser comes back, or the window is closed.
function watchAccounts(id) {
  clearInterval(accountWatch);
  accountWatch = setInterval(async () => {
    if (!$("accounts").open) return clearInterval(accountWatch);
    const answer = await api("accounts", {}).catch(() => null);
    if (!answer?.accounts.some((a) => a.id === id && a.connected)) return;
    clearInterval(accountWatch);
    $("account-note").textContent = "";
    drawAccounts(answer.accounts);
    await refresh();
  }, 2000);
}

$("accounts-button").onclick = () => {
  $("settings").close();
  $("accounts").showModal();
  accounts({});
};
