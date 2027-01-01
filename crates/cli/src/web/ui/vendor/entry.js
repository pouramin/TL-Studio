// What the page needs from CodeMirror and xterm.js, as one script. Rebuild
// with build.sh after changing this or the versions in package.json.
import { basicSetup } from "codemirror";
import { EditorView, keymap, hoverTooltip } from "@codemirror/view";
import { completeAnyWord, insertCompletionText, pickedCompletion } from "@codemirror/autocomplete";
import { EditorState, Compartment, Prec } from "@codemirror/state";
import { indentWithTab } from "@codemirror/commands";
import { HighlightStyle, syntaxHighlighting, syntaxTree, indentUnit } from "@codemirror/language";
import { setDiagnostics, lintGutter } from "@codemirror/lint";
import { openSearchPanel } from "@codemirror/search";
import { tags } from "@lezer/highlight";
import { javascript } from "@codemirror/lang-javascript";
import { html } from "@codemirror/lang-html";
import { css } from "@codemirror/lang-css";
import { json } from "@codemirror/lang-json";
import { python } from "@codemirror/lang-python";
import { rust } from "@codemirror/lang-rust";
import { go } from "@codemirror/lang-go";
import { java } from "@codemirror/lang-java";
import { php } from "@codemirror/lang-php";
import { cpp } from "@codemirror/lang-cpp";
import { markdown } from "@codemirror/lang-markdown";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";

const LANGUAGES = {
  js: () => javascript(), mjs: () => javascript(), cjs: () => javascript(),
  jsx: () => javascript({ jsx: true }), ts: () => javascript({ typescript: true }),
  tsx: () => javascript({ typescript: true, jsx: true }),
  html: () => html(), htm: () => html(), vue: () => html(), svelte: () => html(), svg: () => html(),
  css: () => css(), scss: () => css(), json: () => json(), webmanifest: () => json(),
  py: python, rs: rust, go: go, java: java, php: php,
  c: cpp, h: cpp, cc: cpp, cpp: cpp, hpp: cpp, cs: java, md: markdown,
};

// Colours come from the page's own variables, so both themes work.
const colours = HighlightStyle.define([
  { tag: [tags.keyword, tags.modifier, tags.operatorKeyword], color: "var(--syn-keyword)" },
  { tag: [tags.string, tags.special(tags.string), tags.regexp], color: "var(--syn-string)" },
  { tag: [tags.comment, tags.meta], color: "var(--soft)", fontStyle: "italic" },
  { tag: [tags.number, tags.bool, tags.null, tags.atom], color: "var(--syn-number)" },
  { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: "var(--syn-function)" },
  { tag: [tags.typeName, tags.className, tags.tagName], color: "var(--syn-type)" },
  { tag: [tags.propertyName, tags.attributeName], color: "var(--syn-property)" },
  { tag: tags.heading, fontWeight: "700" },
  { tag: tags.link, textDecoration: "underline" },
]);

const look = EditorView.theme({
  "&": { height: "100%", backgroundColor: "var(--surface)", color: "var(--text)", fontSize: "13px" },
  ".cm-scroller": { fontFamily: 'ui-monospace, "Cascadia Code", Consolas, monospace', lineHeight: "1.6" },
  ".cm-gutters": { backgroundColor: "var(--surface)", color: "var(--soft)", border: "0" },
  ".cm-activeLine, .cm-activeLineGutter": { backgroundColor: "color-mix(in srgb, var(--accent) 7%, transparent)" },
  ".cm-cursor": { borderLeftColor: "var(--text)" },
  "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground": {
    backgroundColor: "color-mix(in srgb, var(--accent) 28%, transparent)",
  },
  ".cm-panels, .cm-tooltip": { backgroundColor: "var(--sunken)", color: "var(--text)", borderColor: "var(--line)" },
  ".cm-tooltip-autocomplete ul li[aria-selected]": { backgroundColor: "var(--accent)", color: "var(--on-accent)" },
});

const WORD = /[\p{L}\p{N}_$]*/u;
// A language server's numbers for the kinds of suggestion.
const KINDS = { 2: "method", 3: "function", 4: "function", 5: "property", 6: "variable", 7: "class", 8: "interface", 9: "namespace", 10: "property", 13: "enum", 14: "keyword", 21: "constant", 22: "class", 25: "type" };

function place(state, pos) {
  const line = state.doc.lineAt(pos);
  const name = state.wordAt(pos);
  return { content: state.doc.toString(), line: line.number - 1, column: pos - line.from, word: name ? state.sliceDoc(name.from, name.to) : "" };
}

// Writes a suggestion, taking `back` characters before the word with it.
const writes = (text, back) => (view, completion, from, to) =>
  view.dispatch({ ...insertCompletionText(view.state, text, Math.max(0, from - back), to), annotations: pickedCompletion.of(completion) });

/** Suggestions, the meaning of a name and jumping to it, asked of `intel`. */
function smart(intel) {
  const suggest = async (context) => {
    const typed = context.matchBefore(WORD) || { from: context.pos, text: "" };
    const member = context.state.sliceDoc(Math.max(0, typed.from - 1), typed.from) === ".";
    if (!context.explicit && !typed.text && !member) return null;
    const items = await intel.complete({ ...place(context.state, context.pos), word: typed.text, member });
    if (context.aborted || !items.length) return null;
    return {
      from: typed.from,
      options: items.map((i) => ({ label: i.label, apply: writes(i.apply || i.label, i.back || 0), detail: i.detail || undefined, info: i.info || undefined, type: KINDS[i.kind] })),
      validFor: /^[\p{L}\p{N}_$]*$/u,
    };
  };
  const definition = (view, pos) => {
    if (!view.state.wordAt(pos)) return false;
    intel.definition(place(view.state, pos));
    return true;
  };
  return [
    EditorState.languageData.of(() => [{ autocomplete: suggest }, { autocomplete: completeAnyWord }]),
    hoverTooltip(async (view, pos) => {
      const name = view.state.wordAt(pos);
      if (!name) return null;
      const text = await intel.hover(place(view.state, pos));
      if (!text) return null;
      return {
        pos: name.from,
        end: name.to,
        above: true,
        create: () => {
          const dom = document.createElement("div");
          dom.className = "cm-hover";
          dom.textContent = text;
          return { dom };
        },
      };
    }),
    // Above the editor's usual keys, which also use Alt with the arrows.
    Prec.high(keymap.of([
      { key: "F12", preventDefault: true, run: (view) => definition(view, view.state.selection.main.head) },
      {
        key: "Shift-F12",
        preventDefault: true,
        run: (view) => {
          const name = view.state.wordAt(view.state.selection.main.head);
          if (name) intel.usages(view.state.sliceDoc(name.from, name.to));
          return true;
        },
      },
      { key: "Alt-ArrowLeft", run: () => intel.back() },
    ])),
    EditorView.domEventHandlers({
      mousedown: (event, view) => {
        if (!(event.ctrlKey || event.metaKey) || event.button !== 0) return false;
        const pos = view.posAtCoords({ x: event.clientX, y: event.clientY });
        if (pos === null || !definition(view, pos)) return false;
        event.preventDefault();
        return true;
      },
    }),
  ];
}

/** A state for one file; `changed` and `save` are called by what the person does. */
function state(path, text, { changed, save, readOnly, intel }) {
  const language = LANGUAGES[path.split(".").pop().toLowerCase()];
  const locked = new Compartment();
  const made = EditorState.create({
    doc: text,
    extensions: [
      basicSetup,
      keymap.of([{ key: "Mod-s", preventDefault: true, run: () => (save(), true) }, indentWithTab]),
      language ? language() : [],
      indentUnit.of(/\.(py|rs|java|php|go|cs)$/.test(path) ? "    " : "  "),
      syntaxHighlighting(colours),
      lintGutter(),
      // Before the language's own keys, so ours are heard.
      intel ? smart(intel) : [],
      look,
      EditorView.lineWrapping,
      locked.of(EditorState.readOnly.of(!!readOnly)),
      EditorView.updateListener.of((update) => update.docChanged && changed(update.state)),
    ],
  });
  return { made, locked };
}

const lockEffect = (locked, readOnly) => locked.reconfigure(EditorState.readOnly.of(readOnly));

/** Errors the editor's own grammar sees, for files the program has no grammar for. */
function grammarErrors(editorState) {
  const found = [];
  syntaxTree(editorState).iterate({
    enter: (node) => {
      if (!node.type.isError || found.length >= 30) return;
      const line = editorState.doc.lineAt(node.from);
      found.push({ line: line.number, column: node.from - line.from + 1 });
    },
  });
  return found;
}

window.TL = { EditorView, state, lockEffect, setDiagnostics, openSearchPanel, grammarErrors, Terminal, FitAddon };
