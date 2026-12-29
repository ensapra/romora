// Focus moved by a script shows in the webview only if the last thing used was a key, and a controller
// is no key: after a tap or a click, `:focus-visible` matches nothing the controller moves to. Asking
// for it (`focus({ focusVisible })`) needs Chrome 145 or Safari 18.4, newer than many devices have.
// So every `:focus-visible` in the app's styles also counts any focus while a controller or the
// keyboard is in use (`body.keys`, input/input.svelte.ts). `:where` keeps the rule's specificity.
export const FOCUS_SHOWN = ":is(:focus-visible, :where(body.keys) :focus)";

/** PostCSS plugin, for both Vite configs. @returns {import("postcss").Plugin} */
export const focusShown = () => ({
  postcssPlugin: "romora-focus-shown",
  Once(root, { result }) {
    // Svelte's preprocessor runs this first, before it scopes a component's rules: `body.keys` would
    // look unused to it and be dropped. The scoped rules come through here again.
    if (result.opts.from?.endsWith(".vite-preprocess.css")) return;
    root.walkRules(/:focus-visible/, (rule) => {
      rule.selector = rule.selector.replaceAll(":focus-visible", FOCUS_SHOWN);
    });
  },
});
