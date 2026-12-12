import mermaid from 'mermaid';
import './wikiDiagram.css';

const maxTextSize = 50000;
mermaid.initialize({
  startOnLoad: false, securityLevel: 'strict', suppressErrorRendering: true, maxTextSize,
  layout: 'dagre', theme: 'neutral', htmlLabels: false, fontFamily: 'system-ui, sans-serif',
  flowchart: {
    useMaxWidth: false, look: 'classic', nodeSpacing: 16, rankSpacing: 30,
    padding: 7, minNodeWidth: 0, wrappingWidth: 144,
  },
  sequence: {
    useMaxWidth: false, look: 'classic', width: 80, height: 38,
    actorMargin: 12, diagramMarginX: 6, messageMargin: 24,
  },
});

let serial = 0;

export async function draw(pre: HTMLElement, signal: AbortSignal) {
  if (signal.aborted) return;
  const source = pre.textContent;
  if (source.length > maxTextSize) throw new Error('Diagram too large');
  const scratch = document.createElement('div');
  scratch.className = 'wiki-measure';
  scratch.setAttribute('aria-hidden', 'true');
  document.body.append(scratch);
  try {
    const { svg } = await mermaid.render(`wiki-diagram-${++serial}`, source, scratch);
    if (signal.aborted) return;
    const image = new Image();
    image.alt = source;
    const url = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
    signal.addEventListener('abort', () => URL.revokeObjectURL(url), { once: true });
    image.src = url;
    await image.decode();
    if (signal.aborted) return;
    const zoom = document.createElement('button');
    zoom.type = 'button';
    zoom.textContent = 'Zoom in';
    zoom.onclick = () => {
      const enlarged = pre.classList.toggle('enlarged');
      zoom.textContent = enlarged ? 'Fit to width' : 'Zoom in';
    };
    pre.className = 'wiki-diagram';
    pre.replaceChildren(zoom, image);
  } finally {
    scratch.remove();
  }
}
