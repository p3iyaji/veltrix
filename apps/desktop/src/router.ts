import { createRouter, createWebHashHistory, type RouteRecordRaw, type RouterHistory } from "vue-router";
import { t } from "./i18n";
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

/**
 * The main destinations (UX §4 sidebar, §5 sitemap), in sidebar order. Titles and purposes
 * are getters, so they're read from the messages (E09-08) when shown.
 */
export const DESTINATIONS = [
  { name: "home", path: "/", get title() { return t("nav.home.title"); }, purpose: "" },
  { name: "projects", path: "/projects", get title() { return t("nav.projects.title"); }, get purpose() { return t("nav.projects.purpose"); } },
  { name: "servers", path: "/servers", get title() { return t("nav.servers.title"); }, get purpose() { return t("nav.servers.purpose"); } },
  { name: "approvals", path: "/approvals", get title() { return t("nav.approvals.title"); }, get purpose() { return t("nav.approvals.purpose"); } },
  { name: "activity", path: "/activity", get title() { return t("nav.activity.title"); }, get purpose() { return t("nav.activity.purpose"); } },
  { name: "settings", path: "/settings", get title() { return t("nav.settings.title"); }, get purpose() { return t("nav.settings.purpose"); } },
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
      component:
        d.name === "home"
          ? HomeView
          : d.name === "activity"
            ? () => import("./views/ActivityView.vue")
            : d.name === "projects"
              ? () => import("./views/ProjectsView.vue")
              : d.name === "approvals"
                ? () => import("./views/ApprovalsView.vue")
                : d.name === "servers"
                  ? () => import("./views/ServersView.vue")
                  : PlaceholderView,
      meta: {
        get title() {
          return d.title;
        },
        get purpose() {
          return d.purpose;
        },
      },
    })),
    // Settings (UX S-24; E09-06): one route, a section each (lib/settings.ts).
    {
      path: "/settings/:section?",
      name: "settings",
      component: () => import("./views/SettingsView.vue"),
      meta: { get title() { return t("nav.settings.title"); } },
    },
    // First run (UX S-01): the app opens it until onboarding is finished (App.vue).
    {
      path: "/welcome",
      name: "onboarding",
      component: () => import("./views/OnboardingView.vue"),
      meta: { get title() { return t("nav.welcome"); }, bare: true },
    },
    // Add a server, and finish one (UX S-19; E25-06).
    {
      path: "/servers/new",
      name: "server-new",
      component: () => import("./views/ServerView.vue"),
      meta: { get title() { return t("nav.serverNew"); } },
    },
    // A change plan: review and apply (UX S-21; E26-06).
    {
      path: "/servers/:serverId/plans/:planId",
      name: "change-plan",
      component: () => import("./views/ChangePlanView.vue"),
      meta: { get title() { return t("nav.changePlan"); } },
    },
    {
      path: "/servers/:serverId",
      name: "server",
      component: () => import("./views/ServerView.vue"),
      meta: { get title() { return t("nav.server"); } },
    },
    // Project overview (UX S-06; E11-03). `projectId` is what useMode reads.
    {
      path: "/projects/:projectId",
      name: "project",
      component: () => import("./views/ProjectView.vue"),
      meta: { get title() { return t("nav.project"); } },
    },
    {
      path: "/projects/:projectId/settings",
      name: "project-settings",
      component: () => import("./views/ProjectView.vue"),
      meta: { get title() { return t("nav.projectSettings"); } },
    },
    {
      path: "/projects/:projectId/pipeline",
      name: "project-pipeline",
      component: () => import("./views/ProjectView.vue"),
      meta: { get title() { return t("nav.projectPipeline"); } },
    },
    {
      path: "/projects/:projectId/runs",
      name: "project-runs",
      component: () => import("./views/ProjectView.vue"),
      meta: { get title() { return t("nav.projectRuns"); } },
    },
    {
      path: "/projects/:projectId/runs/:number",
      name: "project-run",
      component: () => import("./views/ProjectView.vue"),
      meta: { get title() { return t("nav.projectRun"); } },
    },
    // Releases (UX S-15; E28-01).
    {
      path: "/projects/:projectId/releases",
      name: "project-releases",
      component: () => import("./views/ProjectView.vue"),
      meta: { get title() { return t("nav.projectReleases"); } },
    },
    {
      path: "/projects/:projectId/releases/:rid",
      name: "project-release",
      component: () => import("./views/ProjectView.vue"),
      meta: { get title() { return t("nav.projectRelease"); } },
    },
    // Environments (UX S-11, S-12; E27-01).
    {
      path: "/projects/:projectId/environments",
      name: "project-environments",
      component: () => import("./views/ProjectView.vue"),
      meta: { get title() { return t("nav.projectEnvironments"); } },
    },
    {
      path: "/projects/:projectId/environments/:name",
      name: "project-environment",
      component: () => import("./views/ProjectView.vue"),
      meta: { get title() { return t("nav.projectEnvironment"); } },
    },
    {
      path: "/projects/:projectId/dependencies",
      name: "project-dependencies",
      component: () => import("./views/ProjectView.vue"),
      meta: { get title() { return t("nav.projectDependencies"); } },
    },
    {
      path: "/projects/:projectId/discovery",
      name: "discovery-review",
      component: () => import("./views/DiscoveryReviewView.vue"),
      meta: { get title() { return t("nav.discoveryReview"); } },
    },
    {
      path: "/projects/:projectId/files",
      name: "files-review",
      component: () => import("./views/FilesReviewView.vue"),
      meta: { get title() { return t("nav.filesReview"); } },
    },
    {
      path: "/projects/:projectId/config-review",
      name: "config-review",
      component: () => import("./views/ConfigReviewView.vue"),
      meta: { get title() { return t("nav.configReview"); } },
    },
    {
      path: "/activity/jobs/:id",
      name: "job",
      component: () => import("./views/JobView.vue"),
      meta: { get title() { return t("nav.job"); } },
    },
    // The component gallery for design review (E09-02); not in release builds.
    ...(import.meta.env.DEV
      ? [{ path: "/design", name: "design", component: () => import("./views/DesignView.vue"), meta: { get title() { return t("nav.design"); } } }]
      : []),
    { path: "/:pathMatch(.*)*", redirect: "/" },
  ];
  const router = createRouter({ history, routes });
  router.afterEach((to) => {
    document.title =
      to.meta.title && to.name !== "home" ? t("app.documentTitle", { title: to.meta.title }) : t("app.name");
  });
  return router;
}
