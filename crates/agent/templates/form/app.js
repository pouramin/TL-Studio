"use strict";
const $ = (id) => document.getElementById(id);

$("form").onsubmit = (event) => {
  event.preventDefault();
  const entry = { name: $("name").value.trim(), message: $("message").value.trim() };
  if (!entry.name || !entry.message) return;
  // Kept in this browser only; sending it somewhere needs a server.
  const saved = JSON.parse(localStorage.getItem("entries") || "[]");
  saved.push(entry);
  localStorage.setItem("entries", JSON.stringify(saved));
  $("form").reset();
  $("status").textContent = "{{saved}}";
};
