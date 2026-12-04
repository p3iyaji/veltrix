import { createRouter, createWebHashHistory, type RouteRecordRaw, type RouterHistory } from "vue-router";
import HomeView from "./views/HomeView.vue";
import PlaceholderView from "./views/PlaceholderView.vue";

declare module "vue-router" {
  interface RouteMeta {
    /** The screen's name: the document title, the palette, the breadcrumb. */
    title?: string;
    /** What the screen is for, until it is built. */
    purpose?: string;
    /** Shown on its own, without the shell (onboarding). */
    bare?: boolean;
  }
}

/** The main destinations (UX §4 sidebar, §5 sitemap), in sidebar order. */
export const DESTINATIONS = [
  { name: "home", path: "/", title: "Home", purpose: "" },
  { name: "projects", path: "/projects", title: "Projects", purpose: "Your projects: open a folder, clone a repository or start from a template." },
  { name: "servers", path: "/servers", title: "Servers", purpose: "The servers you deploy to, their inspections and change plans." },
  { name: "approvals", path: "/approvals", title: "Approvals", purpose: "Production changes waiting for your confirmation." },
  { name: "activity", path: "/activity", title: "Activity", purpose: "Every job, and the audit log of what changed and who approved it." },
  { name: "settings", path: "/settings", title: "Settings", purpose: "Mode, container runtime, Git, security, updates, privacy, notifications and diagnostics." },
] as const;

export type DestinationName = (typeof DESTINATIONS)[number]["name"];

/**
 * The app's routes, mirroring the object model so deep links work (UX §4). Screens not built
 * yet show what they are for. Hash history: in-app navigation never asks the webview to load
 * another URL, which the core's navigation guard would block (E04-10).
 */
export function createAppRouter(history: RouterHistory = createWebHashHistory()) {
  const routes: RouteRecordRaw[] = [
    ...DESTINATIONS.filter((d) => d.name !== "settings").map((d): RouteRecordRaw => ({
      path: d.path,
      name: d.name,
      component: d.name === "home" ? HomeView : PlaceholderView,
      meta: { title: d.title, purpose: d.purpose },
    })),
    // Settings (UX S-24; E09-06): one route, a section each (lib/settings.ts).
    {
      path: "/settings/:section?",
      name: "settings",
      component: () => import("./views/SettingsView.vue"),
      meta: { title: "Settings" },
    },
    // First run (UX S-01): the app opens it until onboarding is finished (App.vue).
    {
      path: "/welcome",
      name: "onboarding",
      component: () => import("./views/OnboardingView.vue"),
      meta: { title: "Welcome", bare: true },
    },
    {
      path: "/activity/jobs/:id",
      name: "job",
      component: () => import("./views/JobView.vue"),
      meta: { title: "Job" },
    },
    // The component gallery for design review (E09-02); not in release builds.
    ...(import.meta.env.DEV
      ? [{ path: "/design", name: "design", component: () => import("./views/DesignView.vue"), meta: { title: "Design system" } }]
      : []),
    { path: "/:pathMatch(.*)*", redirect: "/" },
  ];
  const router = createRouter({ history, routes });
  router.afterEach((to) => {
    document.title = to.meta.title && to.name !== "home" ? `${to.meta.title} · VELTRIX` : "VELTRIX";
  });
  return router;
}
