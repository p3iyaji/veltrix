import { createRouter, createWebHashHistory, type RouterHistory } from "vue-router";
import HomeView from "./views/HomeView.vue";

/**
 * The app's routes. Screens follow the UX information architecture (E09-04 adds the shell and
 * its navigation). Hash history: in-app navigation never asks the webview to load another URL,
 * which the core's navigation guard would block (E04-10).
 */
export function createAppRouter(history: RouterHistory = createWebHashHistory()) {
  return createRouter({
    history,
    routes: [
      { path: "/", name: "home", component: HomeView },
      // The component gallery for design review (E09-02); not in release builds.
      ...(import.meta.env.DEV
        ? [{ path: "/design", name: "design", component: () => import("./views/DesignView.vue") }]
        : []),
      { path: "/:pathMatch(.*)*", redirect: "/" },
    ],
  });
}
