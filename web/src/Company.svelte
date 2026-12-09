<script lang="ts">
  import type { Graph, Projection } from './layout.ts';
  let { data, graphs }: { data: Projection; graphs: Graph[] } = $props();
</script>

<svelte:head><title>{data.catalogue.title} · agent-company</title></svelte:head>
<a class="skip" href="#structure">Skip to structure</a>
<header>
  <a class="brand" href="#top">ac<span> / agent-company</span></a>
  <span class="edition">Operating model</span>
</header>
<main id="top">
  <div class="hero">
    <p class="eyebrow">Shared intent. Independent action.</p>
    <h1>{data.catalogue.title}<span class="dot">.</span></h1>
    <p class="intro">{data.catalogue.meaning}</p>
    <nav aria-label="Structure views">
      {#each graphs as graph, index}
        <a href={'#' + graph.id}><span>0{index + 1}</span>{graph.label}<span aria-hidden="true">↗</span></a>
      {/each}
      <a href="#vocabulary"><span>04</span>Vocabulary<span aria-hidden="true">↗</span></a>
    </nav>
  </div>
  <div id="structure">
    {#each graphs as graph, index}
      <section id={graph.id} aria-labelledby={graph.id + '-heading'}>
        <div class="section-heading"><span class="number">0{index + 1}</span><div><h2 id={graph.id + '-heading'}>{graph.label}</h2><p>{graph.description}</p></div></div>
        <div class="diagram" role="region" aria-label={graph.label + ' diagram; scroll horizontally to explore'}>
          <svg viewBox={'0 0 ' + graph.width + ' ' + graph.height} style={'min-width:' + Math.min(graph.width, 1000) + 'px;max-width:' + graph.width + 'px'} role="img" aria-labelledby={graph.id + '-title'}>
            <title id={graph.id + '-title'}>{graph.label}. The relationship list below provides a text version.</title>
            <defs><marker id={graph.id + '-arrow'} viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L8,4 L0,8 Z" /></marker></defs>
            {#each graph.edges as edge}
              <g class="edge"><path d={edge.path} marker-end={'url(#' + graph.id + '-arrow)'} /><text x={edge.x} y={edge.y} dy="4">{edge.label}</text></g>
            {/each}
            {#each graph.nodes as node}
              <a href={'#term-' + node.id} aria-label={node.label + ': ' + node.meaning}>
                <g class:role={node.kind === 'role'} class="node" transform={'translate(' + (node.x - node.width / 2) + ',' + (node.y - node.height / 2) + ')'}>
                  <rect width={node.width} height={node.height} rx="8" />
                  <text x="16" y="28" class="kind">{node.kind}</text>
                  <text x="16" y="53" class="label">{node.label}</text>
                </g>
              </a>
            {/each}
          </svg>
        </div>
        <div class="diagram-caption"><span>Follow an arrow to read the relationship. Select a concept for its definition.</span><span>Scroll to explore →</span></div>
        <details class="relationships"><summary>Read relationships as text <span>{graph.edges.length}</span></summary>
          <ul>{#each graph.edges as edge}<li><a href={'#term-' + edge.source}>{data.catalogue.concepts[edge.source as keyof typeof data.catalogue.concepts].label}</a> <span>{edge.label}</span> <a href={'#term-' + edge.target}>{data.catalogue.concepts[edge.target as keyof typeof data.catalogue.concepts].label}</a></li>{/each}</ul>
        </details>
      </section>
    {/each}
  </div>
  <section id="vocabulary" aria-labelledby="vocabulary-heading">
    <div class="section-heading"><span class="number">04</span><div><h2 id="vocabulary-heading">Vocabulary</h2><p>Each concept has one definition, wherever it appears.</p></div></div>
    <div class="terms">
      {#each Object.entries(data.catalogue.concepts) as [id, concept]}
        <article id={'term-' + id} class="term">
          <div class="term-top"><span class="kind">{concept.kind}</span><code>{id}</code></div>
          <h3>{concept.label}</h3><p>{concept.meaning}</p>
          <details><summary>Responsibility and boundary</summary><p><strong>Owns.</strong> {concept.owns}</p><p><strong>Boundary.</strong> {concept.contract}</p></details>
        </article>
      {/each}
    </div>
  </section>
  <footer><span>agent-company / Source-backed structure</span><details><summary>Source and revision</summary><p>{data.source}</p><code>{data.sha256}</code><p>{data.catalogue.status}</p></details><a href="#top">Back to top ↑</a></footer>
</main>

<style>
  :global(*){
    box-sizing:border-box
  }
  :global(html){
    scroll-behavior:smooth;
    scroll-padding-top:24px
  }
  :global(body){
    margin:0;
    background:var(--bg);
    color:var(--fg);
    font-family:var(--sans);
    font-size:var(--fs-read);
    line-height:1.65
  }
  :global(a){
    color:inherit;
    text-underline-offset:4px
  }
  :global(a:focus-visible),:global(summary:focus-visible),.diagram:focus-visible{
    outline:3px solid var(--fg);
    outline-offset:5px
  }
  :global(p){
    margin:0 0 16px
  }
  :global(h1),:global(h2),:global(h3){
    line-height:1.15;
    font-weight:500
  }
  :global(h2){
    font-size:30px;
    margin:0 0 14px;
    letter-spacing:-.025em
  }
  :global(h3){
    font-size:22px;
    margin:10px 0 18px;
    letter-spacing:-.02em
  }
  :global(summary){
    cursor:pointer
  }
  .skip{
    position:absolute;
    top:-70px;
    left:20px;
    background:var(--surface);
    padding:10px;
    z-index:10
  }
  .skip:focus{
    top:10px
  }
  header{
    display:flex;
    justify-content:space-between;
    align-items:center;
    border-bottom:1px solid var(--line);
    padding:25px 5vw
  }
  .brand{
    text-decoration:none;
    font-size:22px;
    font-weight:650;
    letter-spacing:-.03em
  }
  .brand span{
    font-size:var(--fs-body);
    font-weight:400;
    letter-spacing:0;
    margin-left:14px
  }
  .edition,.eyebrow,.kind,.number{
    font-size:var(--fs-meta);
    text-transform:uppercase;
    letter-spacing:.13em
  }
  .edition{
    border:1px solid var(--line-strong);
    border-radius:30px;
    padding:5px 12px
  }
  main{
    max-width:1440px;
    margin:0 auto;
    padding:0 5vw
  }
  .hero{
    padding:76px 0 56px;
    max-width:1100px
  }
  .eyebrow{
    color:var(--dim);
    margin-bottom:14px
  }
  h1{
    font-family:var(--mono);
    font-size:clamp(60px,9vw,116px);
    letter-spacing:-.065em;
    margin:0 0 25px
  }
  .dot{
    color:var(--dim)
  }
  .intro{
    max-width:760px;
    font-size:18px;
    line-height:1.75;
    color:var(--fg-muted)
  }
  nav{
    display:flex;
    flex-wrap:wrap;
    gap:10px;
    margin-top:32px
  }
  nav a{
    display:flex;
    align-items:center;
    gap:15px;
    text-decoration:none;
    border:1px solid var(--line-strong);
    border-radius:4px;
    padding:9px 14px;
    font-size:var(--fs-ui)
  }
  nav a span{
    color:var(--dim)
  }
  nav a:hover{
    background:var(--row)
  }
  section{
    padding:44px 0 48px;
    border-top:1px solid var(--line)
  }
  .section-heading{
    display:flex;
    gap:22px;
    align-items:flex-start;
    max-width:890px
  }
  .number{
    padding-top:6px;
    color:var(--dim)
  }
  .section-heading p{
    color:var(--fg-muted);
    max-width:780px
  }
  .diagram{
    overflow:auto;
    border:1px solid var(--line);
    border-radius:var(--r-l);
    background:var(--termbg);
    margin:20px 0 10px;
    scrollbar-color:var(--line-strong) var(--row)
  }
  .diagram svg{
    display:block;
    width:100%;
    height:auto;
    margin:auto
  }
  marker path{
    fill:var(--dim)
  }
  .edge>path{
    fill:none;
    stroke:var(--dim);
    stroke-width:1.3
  }
  .edge text{
    font-size:var(--fs-meta);
    fill:var(--fg-muted);
    text-anchor:middle;
    paint-order:stroke;
    stroke:var(--termbg);
    stroke-width:7px;
    stroke-linejoin:round
  }
  .node rect{
    fill:var(--row);
    stroke:var(--line-strong);
    stroke-width:1
  }
  .node.role rect{
    fill:var(--surface);
    stroke:var(--dim)
  }
  .node .kind{
    fill:var(--dim);
    font-size:9px
  }
  .node .label{
    fill:var(--fg);
    font-size:var(--fs-read);
    font-weight:550
  }
  .node:hover rect{
    stroke:var(--fg-muted);
    stroke-width:2
  }
  .diagram-caption{
    display:flex;
    justify-content:space-between;
    gap:20px;
    color:var(--dim);
    font-size:var(--fs-meta)
  }
  .relationships{
    margin-top:24px;
    font-size:var(--fs-body)
  }
  .relationships summary span{
    font-size:var(--fs-tag);
    background:var(--surface);
    padding:2px 6px;
    border-radius:10px;
    margin-left:8px
  }
  .relationships ul{
    columns:2;
    padding-left:20px
  }
  .relationships li{
    break-inside:avoid;
    margin:5px 20px 5px 0
  }
  .relationships li span{
    color:var(--dim)
  }
  .terms{
    display:grid;
    grid-template-columns:repeat(3,minmax(0,1fr));
    gap:16px;
    margin-top:24px
  }
  .term{
    padding:24px;
    border:1px solid var(--line);
    border-radius:6px;
    scroll-margin-top:24px
  }
  .term:target{
    background:var(--sel);
    border-color:var(--fg-muted)
  }
  .term-top{
    display:flex;
    justify-content:space-between;
    gap:8px;
    color:var(--dim)
  }
  .term code{
    font-size:var(--fs-meta);
    overflow-wrap:anywhere
  }
  .term p{
    font-size:var(--fs-body);
    color:var(--fg-muted)
  }
  .term details{
    font-size:var(--fs-ui)
  }
  .term details p{
    margin-top:12px
  }
  .term strong{
    font-weight:600
  }
  footer{
    display:flex;
    justify-content:space-between;
    gap:20px;
    border-top:1px solid var(--line);
    padding:30px 0 50px;
    font-size:var(--fs-meta);
    color:var(--dim)
  }
  footer details{
    max-width:40%
  }
  footer code{
    overflow-wrap:anywhere
  }
  footer p{
    margin:8px 0
  }
  @media(max-width:900px){
    .terms{
      grid-template-columns:repeat(2,minmax(0,1fr))
    }
    .relationships ul{
      columns:1
    }
  }
  @media(max-width:560px){
    header{
      padding:18px 6vw
    }
    .brand span{
      font-size:var(--fs-meta);
      margin-left:6px
    }
    .edition{
      font-size:9px
    }
    main{
      padding:0 6vw
    }
    .hero{
      padding:48px 0 36px
    }
    .intro{
      font-size:16px
    }
    nav{
      display:grid;
      grid-template-columns:1fr
    }
    nav a{
      justify-content:space-between
    }
    section{
      padding:32px 0
    }
    .section-heading{
      gap:12px
    }
    h2{
      font-size:25px
    }
    .terms{
      grid-template-columns:1fr
    }
    .term{
      padding:22px
    }
    .diagram-caption{
      display:block
    }
    .diagram-caption span{
      display:block
    }
    footer{
      flex-wrap:wrap
    }
    footer details{
      max-width:100%;
      order:3;
      width:100%
    }
  }
  @media(prefers-reduced-motion:reduce){
    :global(html){
      scroll-behavior:auto
    }
  }
</style>
