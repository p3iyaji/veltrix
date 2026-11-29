import { createApp } from "vue";
import App from "./App.vue";
import { measureRender } from "./metrics";

const start = performance.now();
createApp(App).mount("#app");
void measureRender(start);
