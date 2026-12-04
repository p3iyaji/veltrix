import vueI18n from "@intlify/eslint-plugin-vue-i18n";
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
  // Every user-facing string is in src/i18n/locales (NFR-20, UX §13.2; E09-08): template text
  // and text attributes must come from t(), and every key used must exist and be used.
  ...vueI18n.configs.recommended,
  {
    settings: {
      "vue-i18n": { localeDir: "./src/i18n/locales/*.json", messageSyntaxVersion: "^11.0.0" },
    },
    rules: {
      "@intlify/vue-i18n/no-raw-text": [
        "error",
        {
          attributes: {
            "/.+/": ["title", "aria-label", "aria-description", "aria-placeholder", "aria-roledescription", "aria-valuetext", "placeholder", "alt", "label", "heading", "description", "message"],
          },
          // Punctuation and symbols on their own carry no words to translate.
          ignorePattern: "^[\\s\\-–—·…/|%:,.()\\[\\]+×✓→←#]+$",
        },
      ],
      "@intlify/vue-i18n/no-missing-keys": "error",
      "@intlify/vue-i18n/no-unused-keys": ["error", { extensions: [".ts", ".vue"] }],
      // Messages are ICU (intl-messageformat), not vue-i18n's own syntax; i18n.test.ts parses them.
      "@intlify/vue-i18n/valid-message-syntax": "off",
      "@intlify/vue-i18n/no-html-messages": "error",
    },
  },
  {
    // Stories, the dev-only design gallery and tests never ship.
    files: ["src/**/*.story.vue", "src/views/DesignView.vue", "src/__tests__/**"],
    rules: { "@intlify/vue-i18n/no-raw-text": "off" },
  },
  {
    languageOptions: { globals: { ...globals.browser } },
    rules: {
      // The UI never renders untrusted HTML; log output goes through the safe ANSI renderer (SR-01).
      "vue/no-v-html": "error",
    },
  },
);
