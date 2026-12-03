import type { Component } from "vue";

// Every component story (`*.story.vue`), for the gallery and the accessibility tests.
const modules = import.meta.glob<Component>("../components/**/*.story.vue", {
  import: "default",
  eager: true,
});

export const stories = Object.entries(modules)
  .map(([path, component]) => ({
    name: path.replace(/^.*\//, "").replace(/\.story\.vue$/, ""),
    component,
  }))
  .sort((a, b) => a.name.localeCompare(b.name));
