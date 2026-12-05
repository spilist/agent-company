import dagre from '@dagrejs/dagre';
export type Projection = typeof import('../build/company.json');
export type View = Projection['views'][number];

export function layout(view: View) {
  const graph = new dagre.graphlib.Graph({ multigraph: true });
  graph.setGraph({ rankdir: 'TB', ranksep: 50, nodesep: 30, marginx: 24, marginy: 24 });
  graph.setDefaultEdgeLabel(() => ({}));
  for (const node of view.nodes) graph.setNode(node.id, { width: Math.max(196, node.label.length * 10 + 36), height: 82 });
  for (const [index, edge] of view.edges.entries()) {
    graph.setEdge(edge.source, edge.target, { width: Math.max(70, edge.label.length * 6.5), height: 22 }, String(index));
  }
  dagre.layout(graph);
  return {
    ...view, width: graph.graph().width!, height: graph.graph().height!,
    nodes: view.nodes.map(node => ({ ...node, ...graph.node(node.id) })),
    edges: view.edges.map((edge, index) => {
      const position: { x: number; y: number; points: { x: number; y: number }[] } = graph.edge({ v: edge.source, w: edge.target, name: String(index) });
      return { ...edge, ...position, path: position.points.map((p, i) => `${i ? 'L' : 'M'}${p.x},${p.y}`).join(' ') };
    }),
  };
}
export type Graph = ReturnType<typeof layout>;
