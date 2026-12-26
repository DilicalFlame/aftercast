// The markdown Claude writes, as HTML: headings, lists, tables, quotes, code, bold, italic and
// web links. Everything is escaped first, so nothing in a reply can bring markup of its own.
const esc = s => s.replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
// A time (12:05, 1:02:03.4) is a button that puts the playhead there: `data-at` is a second of what
// the player shows. Not a shape (9:16), the hour of a date, or a time past the end (`clock.end`).
// {{725.4}} or {{12:05.4}}, as Claude is told to write them, is a second of the recording
// (`data-src`): `clock.show` says it as the player does.
const TIME = /(?<![\d:.\w]|\d[-/.]\d{2,4},? )(?:(\d{1,2}):)?(\d{1,2}):([0-5]\d(?:\.\d+)?)(?![\d:]|\s?[ap]m\b)/gi;
const SOURCE = /\{\{\s*(?:(?:(\d+):)?(\d+):)?(\d+(?:\.\d+)?)\s*\}\}/g;
const seconds = (h, m, s) => +((h ?? 0) * 3600 + (m ?? 0) * 60 + +s).toFixed(3);
let clock = {};
const button = (name, at, t) => `<button class="at" data-${name}="${at}" title="Go there">${t}</button>`;
const timed = s => s.replace(TIME, (t, h, m, s) => { const at = seconds(h, m, s); return t === "9:16" || at > (clock.end ?? Infinity) ? t : button("at", at, t); });
const said = at => clock.show?.(at) ?? `${Math.floor(at / 60)}:${String(Math.floor(at % 60)).padStart(2, "0")}`;
const sourced = s => s.replace(SOURCE, (_, h, m, s) => { const at = seconds(h, m, s); return button("src", at, said(at)); });
// The times of an ask, for Claude to be told where in the recording they are.
export const times = (s, how) => [...plain(s, how).matchAll(/data-at="([\d.]+)"[^>]*>([^<]+)/g)].map(m => [m[2], +m[1]]);
export const plain = (s, how = clock) => { clock = how; return timed(esc(s)); };
export const unmarked = (s, how) => { clock = how; return s.replace(SOURCE, (_, h, m, s) => said(seconds(h, m, s))); }; // to copy
// What a block of code is, by the name after its fence: as the ending of its file.
const ENDS = { powershell: "ps1", pwsh: "ps1", bash: "sh", shell: "sh", zsh: "sh", console: "sh", javascript: "js", typescript: "ts", python: "py", rust: "rs", markdown: "md", text: "txt", plaintext: "txt", yaml: "yml" };
// Code spans and links are set aside while the rest is marked, so a `*` in them stays.
function inline(s) {
  const kept = [], keep = html => `\0${kept.push(html) - 1}\0`;
  return esc(s)
    .replace(/`?(\{\{[\d:.\s]+\}\})`?/g, (_, t) => keep(sourced(t)))
    .replace(/`([^`]+)`/g, (_, c) => keep(c.replace(TIME, "") ? `<code>${c}</code>` : timed(c)))
    .replace(/\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g, (_, t, u) => keep(`<a href="${u}" target="_blank" rel="noreferrer">${t}</a>`))
    .replace(/\*\*(.+?)\*\*|__(.+?)__/g, (_, a, b) => `<b>${a ?? b}</b>`)
    .replace(/(^|[^*\w])\*(?!\s)([^*]+?)\*(?![*\w])/g, "$1<i>$2</i>")
    .replace(TIME, t => timed(t))
    .replace(/\0(\d+)\0/g, (_, i) => kept[i]);
}
const cells = l => l.trim().replace(/^\||\|$/g, "").split(/(?<!\\)\|/).map(c => c.trim().replace(/\\\|/g, "|"));
const row = (tag, list, align) => `<tr>${list.map((c, i) => `<${tag}${align[i] ? ` style="text-align:${align[i]}"` : ""}>${inline(c)}</${tag}>`).join("")}</tr>`;
const ITEM = /^(\s*)(?:[-*+]|(\d+)[.)])\s+(.*)$/, RULE = /^\s*\|?(\s*:?-+:?\s*\|)+(\s*:?-+:?)?\s*$/;
const starts = (l, next) => /^\s*(```|#{1,6}\s|>)/.test(l) || ITEM.test(l) || (l.includes("|") && RULE.test(next ?? ""));

export function md(text, how = clock) {
  clock = how;
  const L = text.replace(/\r/g, "").split("\n");
  let out = "", i = 0, m;
  while (i < L.length) {
    const l = L[i];
    if (!l.trim()) i++;
    else if (/^\s*```/.test(l)) {
      const code = [], name = l.match(/^\s*```\s*([\w+#-]*)/)[1].toLowerCase();
      for (i++; i < L.length && !/^\s*```/.test(L[i]); i++) code.push(L[i]);
      i++; out += `<div class="code"><div class="top"><span>${ENDS[name] ?? (name || "txt")}</span><button class="copy" title="Copy the code">Copy</button></div><pre><code>${esc(unmarked(code.join("\n"), how))}</code></pre></div>`;
    } else if (l.includes("|") && RULE.test(L[i + 1] ?? "")) {
      const align = cells(L[i + 1]).map(c => (c.endsWith(":") ? (c.startsWith(":") ? "center" : "right") : ""));
      let body = "";
      for (i += 2; i < L.length && L[i].includes("|"); i++) body += row("td", cells(L[i]), align);
      out += `<div class="scroll"><table><thead>${row("th", cells(l), align)}</thead><tbody>${body}</tbody></table></div>`;
    } else if ((m = l.match(/^\s*(#{1,6})\s+(.*)$/))) { out += `<h4>${inline(m[2])}</h4>`; i++; }
    else if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(l)) { out += "<hr>"; i++; }
    else if (/^\s*>/.test(l)) {
      const q = [];
      for (; i < L.length && /^\s*>/.test(L[i]); i++) q.push(L[i].replace(/^\s*>\s?/, ""));
      out += `<blockquote>${md(q.join("\n"))}</blockquote>`;
    } else if ((m = l.match(ITEM))) {
      const tag = m[2] ? "ol" : "ul", start = m[2] && m[2] !== "1" ? ` start="${m[2]}"` : "", deep = m[1].length, items = [];
      while (i < L.length) {
        const it = L[i].match(ITEM);
        if (it && it[1].length <= deep) { if (!!it[2] !== !!m[2]) break; items.push([it[3]]); i++; }
        else if (/^\s/.test(L[i]) && L[i].trim()) { items.at(-1).push(L[i].slice(deep + 2)); i++; } // under the item
        else if (!L[i].trim() && ITEM.test(L[i + 1] ?? "")) i++;
        else break;
      }
      out += `<${tag}${start}>${items.map(([first, ...rest]) => `<li>${inline(first)}${rest.length ? md(rest.join("\n")) : ""}</li>`).join("")}</${tag}>`;
    } else {
      const p = [l];
      for (i++; i < L.length && L[i].trim() && !starts(L[i], L[i + 1]); i++) p.push(L[i]);
      out += `<p>${p.map(inline).join("<br>")}</p>`;
    }
  }
  return out;
}
