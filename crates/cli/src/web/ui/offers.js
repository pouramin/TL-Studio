"use strict";
// Providers with free models: pick one, make a key on its own site, paste it
// here. Uses what app.js declares.

let offers = null;
let trials = {};

function trialLine(model, result) {
  const line = element("p", result.passed ? "hint good" : "hint bad", outcomeText(model, result));
  line.dir = "auto";
  return line;
}

// Tries a few of a provider's free models, one after another.
async function testFree(offer, button, results) {
  button.disabled = true;
  results.replaceChildren(element("p", "hint", t("testing")));
  try {
    const listed = await api("models", { provider: offer.id });
    const wanted = (listed.free.length ? listed.free : offer.models.filter((m) => listed.models.includes(m))).slice(0, 3);
    if (!wanted.length) throw new Error(t("noFreeToTest"));
    results.replaceChildren();
    for (const model of wanted) {
      const waiting = element("p", "hint", model + " — " + t("testing"));
      waiting.dir = "auto";
      results.append(waiting);
      const result = await api("trial", { provider: offer.id, model });
      (trials[offer.id] ||= {})[model] = result;
      waiting.replaceWith(trialLine(model, result));
    }
  } catch (error) {
    results.replaceChildren(element("p", "hint bad", error.message));
  }
  button.disabled = false;
}

async function openOffers(refresh) {
  if (!$("offers").open) $("offers").showModal();
  $("offers-note").textContent = t("loading");
  try {
    offers = await api("offers", { refresh: !!refresh });
    trials = (await api("trials")) || {};
  } catch (error) {
    $("offers-note").textContent = error.message;
    return;
  }
  drawOffers();
}

function offerCard(offer) {
  const card = element("div", "card offer");
  const head = element("div", "row");
  head.append(element("strong", "", offer.name), element("bdi", "hint", offer.host), element("span", "grow"));
  if (offer.freeCount) head.append(element("span", "badge", t("freeCount").replace("$", offer.freeCount.toLocaleString(lang))));
  if (offer.connected) head.append(element("span", "badge good-badge", t("connected")));
  card.append(head);
  const about = t("offerAbout")[offer.id];
  if (about) card.append(element("p", "hint", about));
  if (offer.models.length) {
    const names = element("p", "hint offer-models", offer.models.join(" · "));
    names.dir = "ltr";
    card.append(names);
  }

  const act = element("div", "joined");
  const note = element("p", "hint bad");
  note.setAttribute("role", "status");
  const use = element("button", "btn primary small", t(offer.connected || !offer.needsKey ? "useIt" : "connectIt"));
  use.type = "submit";
  const key = element("input");
  key.type = "password";
  key.autocomplete = "off";
  key.dir = "ltr";
  key.placeholder = t("pasteKey");
  if (offer.keyUrl) {
    const link = element("a", "btn secondary small", t(offer.kind === "local" ? "getProgram" : offer.kind === "found" ? "openDocs" : "getKey"));
    link.href = offer.keyUrl;
    link.target = "_blank";
    link.rel = "noopener noreferrer";
    act.append(link);
  }
  if (offer.needsKey && !offer.connected) act.append(key);
  act.append(use);
  const results = element("div", "trials");
  if (offer.connected) {
    const test = element("button", "btn secondary small", t("testFree"));
    test.type = "button";
    test.onclick = () => testFree(offer, test, results);
    act.append(test);
  }
  for (const [model, result] of Object.entries(trials[offer.id] || {})) results.append(trialLine(model, result));
  const form = element("form");
  form.append(act, note);
  form.onsubmit = async (e) => {
    e.preventDefault();
    if (offer.needsKey && !offer.connected && !key.value.trim()) {
      note.textContent = t("keyNeeded");
      return;
    }
    // A provider found in the database has not been checked by anyone here.
    if (offer.kind === "found" && !offer.connected && !(await ask(t("foundSure"), offer.host, offer.name, t("connectIt")))) return;
    use.disabled = true;
    note.textContent = t("loading");
    try {
      await useProvider(offer.id, key.value.trim());
    } catch (error) {
      note.textContent = error.message;
    }
    use.disabled = false;
  };
  card.append(form, results);
  return card;
}

// Connects, then picks a free model so the person can start at once.
async function useProvider(id, key) {
  const { kept } = await api("connect", { provider: id, key });
  const listed = await api("models", { provider: id });
  // OpenRouter has one name that always means "some free model".
  const first = listed.free.includes("openrouter/free") ? "openrouter/free" : listed.free[0];
  if (first) await api("connect", { provider: id, key: "", model: first });
  await refresh();
  $("offers").close();
  openSettings();
  models = listed.models;
  freeModels = new Set(listed.free);
  showModels(models);
  const said = first ? t("pickedFree") : t("pickModel");
  $("settings-note").textContent = kept ? said + " " + t("kept") + kept : said;
}

function drawOffers() {
  const wanted = $("offers-search").value.trim().toLowerCase();
  const shown = offers.providers.filter((o) => !wanted || (o.name + " " + o.id + " " + o.models.join(" ")).toLowerCase().includes(wanted));
  const groups = [
    ["groupConnected", null, shown.filter((o) => o.connected)],
    ["groupTier", "groupTierWhy", shown.filter((o) => !o.connected && o.kind === "tier")],
    ["groupLocal", "groupLocalWhy", shown.filter((o) => o.kind === "local")],
    ["groupFound", "groupFoundWhy", shown.filter((o) => !o.connected && o.kind === "found")],
  ];
  $("offers-list").replaceChildren(
    ...groups.flatMap(([title, why, list]) => {
      if (!list.length) return [];
      const head = [element("h3", "", t(title) + " (" + list.length.toLocaleString(lang) + ")")];
      if (why) head.push(element("p", "hint", t(why)));
      return [...head, ...list.map(offerCard)];
    }),
  );
  const when = offers.at ? t("updatedAt") + " " + new Date(offers.at * 1000).toLocaleDateString(lang) : "";
  $("offers-note").textContent = offers.error ? t("offersOffline") + " " + offers.error : when;
}

$("offers-refresh").onclick = () => openOffers(true);
$("offers-search").oninput = () => offers && drawOffers();
$("free-button").onclick = () => {
  $("settings").close();
  openOffers();
};
$("welcome-free").onclick = () => openOffers();
