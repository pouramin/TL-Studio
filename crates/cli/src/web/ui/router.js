"use strict";
// Which model does which kind of task, and what this month has used. Uses what
// app.js declares.

const TIERS = ["free", "cheap", "strong"];

function drawUsed(used) {
  const rows = TIERS.filter((tier) => used?.[tier]).map((tier) => {
    const { tokens, cost } = used[tier];
    const line = element("p", "hint", t("tier_" + tier) + ": " + tokens.toLocaleString(lang) + " " + t("tokensWord") + " · $" + cost.toFixed(4));
    line.dir = "auto";
    return line;
  });
  $("router-used").replaceChildren(...(rows.length ? rows : [element("p", "hint", t("nothingUsed"))]));
}

function tierRow(tier, set) {
  const box = element("fieldset", "tier");
  const provider = element("select");
  provider.id = `tier-${tier}-provider`;
  const none = element("option", "", t(tier === "free" ? "anyFree" : "notSet"));
  none.value = "";
  provider.append(none, ...info.providers.map((p) => {
    const option = element("option", "", p.name + (p.connected ? " ✓" : ""));
    option.value = p.id;
    return option;
  }));
  provider.value = set.provider || "";
  const model = element("input");
  model.id = `tier-${tier}-model`;
  model.dir = "ltr";
  model.placeholder = t("model");
  model.value = set.model || "";
  provider.onchange = () => {
    model.value = info.providers.find((p) => p.id === provider.value)?.model || "";
  };
  box.append(element("legend", "", t("tier_" + tier)), element("small", "hint", t("about_" + tier)), provider, model);
  if (tier !== "free") {
    const price = element("input");
    price.id = `tier-${tier}-price`;
    price.dir = "ltr";
    price.inputMode = "decimal";
    price.placeholder = t("pricePerMillion");
    price.value = set.price || "";
    box.append(price);
  }
  return box;
}

$("router-button").onclick = async () => {
  $("settings").close();
  const { config, used, jevKey } = await api("router", {});
  $("router-by").value = config?.by || "rules";
  $("jev-key").value = "";
  $("jev-key").placeholder = jevKey ? t("keySaved") : "";
  $("router-by").onchange();
  $("router-on").checked = config?.on === true;
  $("router-budget").value = config?.budget || "";
  $("router-tiers").replaceChildren(...TIERS.map((tier) => tierRow(tier, config?.[tier] || {})));
  drawUsed(used);
  $("router-note").textContent = "";
  $("router").showModal();
};

$("router-by").onchange = () => ($("jev-row").hidden = $("router-by").value !== "jev");

$("router-form").onsubmit = async (e) => {
  e.preventDefault();
  const config = { on: $("router-on").checked, by: $("router-by").value, budget: $("router-budget").value };
  for (const tier of TIERS) {
    const value = (name) => $(`tier-${tier}-${name}`)?.value || "";
    config[tier] = { provider: value("provider"), model: value("model"), price: value("price") };
  }
  try {
    await api("router", { config, jevKey: $("jev-key").value });
    $("router").close();
  } catch (error) {
    $("router-note").textContent = error.message;
  }
};
