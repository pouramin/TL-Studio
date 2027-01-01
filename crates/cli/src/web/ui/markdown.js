"use strict";
// The little of Markdown models use, built as elements: nothing of the text is
// ever read as HTML.

function inlineMarkdown(parent, text) {
  const pattern = /(`[^`\n]+`)|(\*\*[^\n]+?\*\*)|(\[[^\]\n]+\]\(https?:\/\/[^)\s]+\))/g;
  let last = 0;
  for (const found of text.matchAll(pattern)) {
    parent.append(text.slice(last, found.index));
    const [all, code, bold, link] = found;
    if (code) {
      const node = document.createElement("code");
      node.dir = "ltr";
      node.textContent = code.slice(1, -1);
      parent.append(node);
    } else if (bold) {
      const node = document.createElement("strong");
      inlineMarkdown(node, bold.slice(2, -2));
      parent.append(node);
    } else {
      const node = document.createElement("a");
      const split = link.indexOf("](");
      node.textContent = link.slice(1, split);
      node.href = link.slice(split + 2, -1);
      node.target = "_blank";
      node.rel = "noopener";
      parent.append(node);
    }
    last = found.index + all.length;
  }
  parent.append(text.slice(last));
}

function markdown(text) {
  const out = document.createDocumentFragment();
  const add = (tag) => {
    const node = document.createElement(tag);
    node.dir = "auto";
    out.append(node);
    return node;
  };
  let block = null; // the paragraph or list being filled
  let code = null;
  for (const line of text.split("\n")) {
    if (line.trimStart().startsWith("```")) {
      if (code) {
        code = null;
      } else {
        code = add("pre");
        code.dir = "ltr";
      }
      block = null;
      continue;
    }
    if (code) {
      code.append(line + "\n");
      continue;
    }
    const heading = line.match(/^#{1,6}\s+(.*)/);
    const item = line.match(/^\s*(?:([-*])|\d+[.)])\s+(.*)/);
    if (heading) {
      inlineMarkdown(add("h4"), heading[1]);
      block = null;
    } else if (item) {
      const tag = item[1] ? "UL" : "OL";
      if (!block || block.tagName !== tag) {
        block = add(tag.toLowerCase());
        const first = parseInt(line.trim(), 10);
        if (tag === "OL" && first > 1) block.start = first;
      }
      const entry = document.createElement("li");
      inlineMarkdown(entry, item[2]);
      block.append(entry);
    } else if (!line.trim()) {
      block = null;
    } else {
      if (!block || block.tagName !== "P") block = add("p");
      else block.append("\n");
      inlineMarkdown(block, line);
    }
  }
  return out;
}
