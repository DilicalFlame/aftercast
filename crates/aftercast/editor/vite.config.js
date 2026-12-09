import { readFileSync, writeFileSync } from "node:fs";
import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// The page is one file, embedded in the aftercast binary: the script and the styles go
// into it, and it is written to ../src/editor.html.
const onePage = {
  name: "one-page",
  enforce: "post",
  generateBundle(_, bundle) {
    const page = bundle["index.html"];
    let html = page.source;
    for (const [name, file] of Object.entries(bundle)) {
      if (name.endsWith(".js")) {
        const code = file.code.replaceAll("</script", "<\/script");
        html = html.replace(/<script type="module"[^>]*><\/script>/, () => `<script type="module">${code}</script>`);
        delete bundle[name];
      } else if (name.endsWith(".css")) {
        html = html.replace(/<link rel="stylesheet"[^>]*>/, () => `<style>${file.source}</style>`);
        delete bundle[name];
      }
    }
    page.source = html;
  },
  closeBundle() {
    writeFileSync("../src/editor.html", readFileSync("dist/index.html"));
  },
};

export default defineConfig({
  plugins: [svelte(), onePage],
  build: { target: "es2022", cssCodeSplit: false, modulePreload: false },
});
