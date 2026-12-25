import assert from "node:assert";
import { readFileSync } from "node:fs";
import { test } from "node:test";

test("the editor's page asks its own project, not the shelf", () => {
  const page = readFileSync(new URL("../../editor.html", import.meta.url), "utf8");
  const [script] = page.match(/(?<=<script>)[\s\S]*?(?=<\/script>)/);
  let base;
  const document = { createElement: () => (base = {}), head: { append: () => {} } };
  new Function("document", "location", script)(document, { search: "?p=2026 a/b" });
  assert.equal(base.href, "/p/2026%20a%2Fb/");
});
