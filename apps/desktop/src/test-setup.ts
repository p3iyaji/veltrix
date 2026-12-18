import { config } from "@vue/test-utils";
import { i18n } from "@/i18n";

// Every mounted component gets the app's messages (E09-08), as in main.ts.
config.global.plugins.push(i18n);

// jsdom has no matchMedia; the Toaster follows the OS theme through it. Tests see light mode.
if (!window.matchMedia) {
  window.matchMedia = (query: string) =>
    ({
      matches: false,
      media: query,
      onchange: null,
      addEventListener: () => {},
      removeEventListener: () => {},
      addListener: () => {},
      removeListener: () => {},
      dispatchEvent: () => false,
    }) as MediaQueryList;
}

// jsdom doesn't lay out or scroll; the palette's list scrolls its highlighted option into view.
if (!Element.prototype.scrollIntoView) {
  Element.prototype.scrollIntoView = () => {};
}

// jsdom has no ResizeObserver; the pipeline graph (Vue Flow) measures its pane and nodes with
// it. Tests don't lay out, so nothing is ever observed.
const withObserver = window as unknown as { ResizeObserver?: unknown };
withObserver.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
};
