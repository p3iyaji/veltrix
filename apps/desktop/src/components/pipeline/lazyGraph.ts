// The pipeline graph, loaded when first shown (it brings in Vue Flow). A failed load is retried:
// in the desktop's webview a module import can fail once, for instance while the development
// server rebuilds its dependencies, and a failed async component otherwise leaves an empty box.
// After the retries, a message replaces the graph and points to the list view.
import { defineAsyncComponent, type Component } from "vue";
import GraphUnavailable from "./GraphUnavailable.vue";

/** How many times a failed load is tried again, and the wait before each try. */
export const GRAPH_RETRIES = 2;
const WAIT_MS = 300;

/** `load` is the import itself; tests give their own. */
export function lazyGraphView<T extends Component = typeof import("./GraphView.vue")["default"]>(
  load: () => Promise<T | { default: T }> = () => import("./GraphView.vue") as never,
) {
  return defineAsyncComponent<T>({
    loader: load,
    errorComponent: GraphUnavailable,
    onError(_error, retry, fail, attempts) {
      if (attempts <= GRAPH_RETRIES) setTimeout(retry, WAIT_MS * attempts);
      else fail();
    },
  });
}
