// Names that are used and never brought in, looked for in the built page: a page with one
// compiles, and falls over when it is opened.
import globals from "globals";

export default [{
  files: ["**/*.js"],
  languageOptions: { globals: { ...globals.browser, chrome: "readonly" } },
  rules: { "no-undef": "error" },
}];
