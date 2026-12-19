// Automatic left-to-right layout of the pipeline's DAG (UX §12.3; spike S7). The only file
// that imports dagre. It runs only without a layout file, or on Tidy up: edits never lay out
// existing nodes again.
import dagre from "@dagrejs/dagre";
import { NODE_HEIGHT, NODE_WIDTH, type Positions, type Stage } from "./model";

export { NODE_HEIGHT, NODE_WIDTH };

export function autoLayout(stages: Stage[]): Positions {
  const g = new dagre.graphlib.Graph();
  g.setGraph({ rankdir: "LR", nodesep: 32, ranksep: 72, marginx: 16, marginy: 16 });
  g.setDefaultEdgeLabel(() => ({}));
  for (const s of stages) g.setNode(s.id, { width: NODE_WIDTH, height: NODE_HEIGHT });
  for (const s of stages) for (const d of s.dependsOn) g.setEdge(d, s.id);
  dagre.layout(g);
  const out: Positions = {};
  for (const s of stages) {
    const n = g.node(s.id) as { x: number; y: number } | undefined;
    // dagre gives centres; the graph places nodes by their top-left corner.
    out[s.id] = n ? { x: Math.round(n.x - NODE_WIDTH / 2), y: Math.round(n.y - NODE_HEIGHT / 2) } : { x: 0, y: 0 };
  }
  return out;
}
