import pluginVue from "eslint-plugin-vue";
import globals from "globals";
import tseslint from "typescript-eslint";

export default tseslint.config(
  { ignores: ["dist/", "src-tauri/"] },
  ...tseslint.configs.recommended,
  ...pluginVue.configs["flat/recommended"],
  {
    files: ["**/*.vue"],
    languageOptions: { parserOptions: { parser: tseslint.parser } },
  },
  {
    // shadcn-vue components (E09-02) keep their upstream names: Button, Tabs, Tooltip, ...
    files: ["src/components/ui/**/*.vue"],
    rules: { "vue/multi-word-component-names": "off", "vue/require-default-prop": "off" },
  },
  {
    // Tests build small throwaway components to mount.
    files: ["src/__tests__/**"],
    rules: { "vue/one-component-per-file": "off" },
  },
  {
    languageOptions: { globals: { ...globals.browser } },
    rules: {
      // The UI never renders untrusted HTML; log output goes through the safe ANSI renderer (SR-01).
      "vue/no-v-html": "error",
    },
  },
);
