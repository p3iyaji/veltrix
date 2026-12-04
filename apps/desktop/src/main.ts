import { createPinia } from "pinia";
import { createApp } from "vue";
import App from "./App.vue";
import "./styles/main.css";
import { initTheme } from "./lib/theme";
import { i18n } from "./i18n";
import { createAppRouter } from "./router";

// Before the first paint, so the app opens in the remembered theme.
initTheme();
createApp(App).use(createPinia()).use(i18n).use(createAppRouter()).mount("#app");
