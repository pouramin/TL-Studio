"use strict";
const KEY = "items";
const $ = (id) => document.getElementById(id);

// Data stays in this browser. A damaged value must not stop the page.
function load() {
  try {
    const saved = JSON.parse(localStorage.getItem(KEY));
    return Array.isArray(saved) ? saved : [];
  } catch {
    return [];
  }
}
let items = load();

function save() {
  localStorage.setItem(KEY, JSON.stringify(items));
  draw();
}

function draw() {
  $("empty").hidden = items.length > 0;
  $("items").replaceChildren(
    ...items.map((text, index) => {
      const row = document.createElement("li");
      const label = document.createElement("span");
      label.textContent = text; // never innerHTML: this is what the person typed
      const remove = document.createElement("button");
      remove.type = "button";
      remove.textContent = "{{remove}}";
      remove.onclick = () => {
        items.splice(index, 1);
        save();
      };
      row.append(label, remove);
      return row;
    }),
  );
}

$("add").onsubmit = (event) => {
  event.preventDefault();
  const text = $("text").value.trim();
  if (!text) return;
  items.push(text);
  $("text").value = "";
  save();
};
draw();
