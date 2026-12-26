// node src/md.test.mjs
import assert from "node:assert/strict";
import { md, plain } from "./md.js";
assert.equal(md("| a | b |\n|---|--:|\n| `x|y` | 2 |").includes("<table>"), true);
assert.match(md("| a | b |\n|---|--:|\n| 1 | 2 |"), /<th>a<\/th><th style="text-align:right">b<\/th>.*<td>1<\/td>/);
assert.equal(md("<img src=x onerror=alert(1)>"), "<p>&lt;img src=x onerror=alert(1)&gt;</p>");
assert.equal(md("[x](javascript:alert(1))").includes("<a"), false);
assert.equal(md("## T\n- a\n  - b\n- **c** `*d*`"), "<h4>T</h4><ul><li>a<ul><li>b</li></ul></li><li><b>c</b> <code>*d*</code></li></ul>");
assert.equal(md("2. two\n3. three"), '<ol start="2"><li>two</li><li>three</li></ol>');
assert.equal(md("```\n<b>\n```\nafter\nmore"), '<div class="code"><button class="copy" title="Copy the code">Copy</button><pre><code>&lt;b&gt;</code></pre></div><p>after<br>more</p>');
const ats = html => [...html.matchAll(/data-at="([\d.]+)"/g)].map(m => +m[1]);
assert.deepEqual(ats(md("Cut 0:32.4 to **1:02:03**, and `12:05`.")), [32.4, 3723, 725]);
assert.deepEqual(ats(md("a 9:16 short, 16:9, at 4:50 pm, `a 1:20`, 1:2:3:4, [1:20](https://x.y/1:20)")), []);
assert.equal(plain("<b> 0:05"), '&lt;b&gt; <button class="at" data-at="5" title="Go there">0:05</button>');
console.log("ok");
