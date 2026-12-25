// node src/md.test.mjs
import assert from "node:assert/strict";
import { md } from "./md.js";
assert.equal(md("| a | b |\n|---|--:|\n| `x|y` | 2 |").includes("<table>"), true);
assert.match(md("| a | b |\n|---|--:|\n| 1 | 2 |"), /<th>a<\/th><th style="text-align:right">b<\/th>.*<td>1<\/td>/);
assert.equal(md("<img src=x onerror=alert(1)>"), "<p>&lt;img src=x onerror=alert(1)&gt;</p>");
assert.equal(md("[x](javascript:alert(1))").includes("<a"), false);
assert.equal(md("## T\n- a\n  - b\n- **c** `*d*`"), "<h4>T</h4><ul><li>a<ul><li>b</li></ul></li><li><b>c</b> <code>*d*</code></li></ul>");
assert.equal(md("2. two\n3. three"), '<ol start="2"><li>two</li><li>three</li></ol>');
assert.equal(md("```\n<b>\n```\nafter\nmore"), "<pre><code>&lt;b&gt;</code></pre><p>after<br>more</p>");
console.log("ok");
