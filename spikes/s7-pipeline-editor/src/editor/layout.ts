// Automatic left-to-right DAG layout when no layout file exists (Config Spec §8.3).
import dagre from "@dagrejs/dagre";
import type { Pipeline, Positions } from "./model";

export const NODE_W = 180;
export const NODE_H = 56;

export function autoLayout(p: Pipeline, saved: Positions): Positions {
  const g = new dagre.graphlib.Graph();
  g.setGraph({ rankdir: "LR", nodesep: 24, ranksep: 64 });
  g.setDefaultEdgeLabel(() => ({}));
  for (const s of p.stages) g.setNode(s.id, { width: NODE_W, height: NODE_H });
  for (const s of p.stages) for (const d of s.depends_on ?? []) if (g.hasNode(d)) g.setEdge(d, s.id);
  dagre.layout(g);
  const out: Positions = {};
  for (const s of p.stages) {
    const n = g.node(s.id);
    out[s.id] = saved[s.id] ?? { x: n.x - NODE_W / 2, y: n.y - NODE_H / 2 };
  }
  return out;
}
