<script lang="ts">
  import { resolve } from '$app/paths';
  import Whiteboard from '../../Whiteboard.svelte';
  import QuestionCard from '../../QuestionCard.svelte';
  import Plots from '../../Plots.svelte';
  import Zoom from '../../Zoom.svelte';
  import Decisions from '../../Decisions.svelte';
  import Goals from '../../Goals.svelte';
  import Waiting from '../../Waiting.svelte';
  import WorkSummary from '../../WorkSummary.svelte';
  import Products from '../../Products.svelte';
  import Records from '../../Records.svelte';
  import Conditions from '../../Conditions.svelte';
  import Conversation from '../../Conversation.svelte';
  import Capacity from '../../Capacity.svelte';
  import { limits } from '../../limits.ts';
  import { parseSessions } from '../../../../vendor/overlord/web/src/protocol';
  import Composer from '../../Composer.svelte';
  import { ATLAS, ATLAS_DECISIONS, ATLAS_DRAFT, ATLAS_HOSTS, ATLAS_LIMITS, ATLAS_MACHINES, ATLAS_NOW, ATLAS_QUESTION_STATES, ATLAS_STACK, ATLAS_THREADS, ATLAS_TOKENS, atlasOutbox, atlasQuestion } from '../../design-fixtures.ts';
  import { boardOf, type ImageRef } from '../../workspace.ts';
  import { applyTheme, rememberedOverlord, type Theme } from '../../theme';

  const AREAS = [['tokens', 'Tokens & Type'], ['capacity', 'Capacity'], ['stack', 'First screen'], ['post-its', 'Post-its'], ['decisions', 'Decisions First'], ['decision', 'Decision'], ['goals', 'Whiteboards'], ['conditions', 'Conditions'], ['conversation', 'Messages & Input'], ['controls', 'Buttons & Chips']] as const;
  const params = new URLSearchParams(location.search);
  let only = $state(params.get('only') ?? '');
  const capture = params.get('capture') === '1';
  const visible = (id: string) => !only || only === id;
  const asked = params.get('theme');
  const theme: Theme = asked === 'light' || asked === 'dark' ? asked : 'system';
  if (theme !== 'system') applyTheme(theme);
  const withTheme = (query: string) => theme === 'system' ? query : `${query}${query ? '&' : '?'}theme=${theme}`;
  const overlord = rememberedOverlord();
  function focusArea(id: string) { only = id; history.replaceState({}, '', withTheme(id ? `?only=${encodeURIComponent(id)}` : '') || location.pathname); }
  const board = boardOf(ATLAS, 'other')!;
  const hosts = new Map(ATLAS_HOSTS.map(h => [h.name, h.sessions ? parseSessions(h).sessions : null]));
  const decision = ATLAS.threads.find(t => t.id === ATLAS_THREADS.decision)!;
  const outbox = atlasOutbox([ATLAS_DRAFT]);
  const none = atlasOutbox([]);
  const upload = (): Promise<ImageRef> => Promise.reject(new Error('The specimen page keeps no image.'));
  const loadImage = () => Promise.reject(new Error('No image'));
  const loadEvidence = () => Promise.reject(new Error('No evidence'));
  const send = () => Promise.resolve(false);
  const noop = () => {};
  const value = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  let pressed = $state(true);
  </script>
<svelte:head><title>Board design atlas · AC</title></svelte:head>
{#snippet head(id: string, title: string)}<div class="atlas-sec-head"><h2>{title}</h2>{#if !only}<button type="button" onclick={() => focusArea(id)}>Focus</button>{/if}</div>{/snippet}
<div class="atlas-page" class:solo={!!only} class:capture>
  {#if !only}
    <header class="atlas-topbar">
      <div class="atlas-title"><strong>Agent Company Board Atlas</strong><span>Live board components on overlord's tokens, drawn from sample records</span></div>
      <nav class="atlas-nav" aria-label="Atlas areas">{#each AREAS as [id, label] (id)}<a href={withTheme(`?only=${id}`)} onclick={e => { e.preventDefault(); focusArea(id); }}>{label}</a>{/each}{#each ['system', 'light', 'dark'] as mode (mode)}<a href={mode === 'system' ? location.pathname : `?theme=${mode}`} aria-current={theme === mode ? 'true' : undefined}>{mode === 'system' ? 'Auto' : mode}</a>{/each}{#if overlord}<a href={`${overlord}/design${theme === 'system' ? '' : `?theme=${theme}`}`}>Overlord atlas</a>{/if}<a class="atlas-home" href={resolve('/')}>← Board</a></nav>
    </header>
  {:else if !capture}<div class="atlas-solo-bar"><button type="button" onclick={() => focusArea('')}>← All areas</button><span>{only}</span></div>{/if}
  <main class="atlas-grid">
    {#if visible('tokens')}<section class="atlas-section full" data-area="tokens">{@render head('tokens', 'Overlord Tokens & Typography')}
      <div class="frame">
        {#each ATLAS_TOKENS as group (group.title)}<div><h3>{group.title}</h3><div class="swatch-grid">{#each group.tokens as [name, role] (name)}<div class="swatch-card"><svg class="swatch-chip" aria-hidden="true"><rect width="100%" height="100%" fill={`var(${name})`} /></svg><span class="swatch-meta"><strong>{name}</strong><span class="swatch-role">{role}</span><code>{value(name)}</code></span></div>{/each}</div></div>{/each}
        <div><h3>Type</h3><div class="typo-box">
          <div class="typo-row"><span class="typo-tag">Title 17px</span><strong style:font-size="var(--fs-title)">Connect to the workspace</strong></div>
          <div class="typo-row"><span class="typo-tag">Heading 15px</span><strong style:font-size="var(--fs-read)">First use, without the friction</strong></div>
          <div class="typo-row"><span class="typo-tag">Prose 15px</span><span class="prose" style:font-size="var(--fs-read)">첫 사용이 내 도움 없이 되게 해 주세요. The words a person wrote.</span></div>
          <div class="typo-row"><span class="typo-tag">Body 13px</span><span>Observe the installation journey</span></div>
          <div class="typo-row"><span class="typo-tag">Meta 12px</span><span class="muted">Latest message: Delivered; not yet seen · 4 ↗</span></div>
          <div class="typo-row"><span class="typo-tag">Tag 10px</span><span style:font-size="var(--fs-tag)" style:letter-spacing=".05em" style:color="var(--dim)">SESSION / CURRENT INTERPRETATION</span></div>
        </div></div>
      </div>
    </section>{/if}
    {#if visible('capacity')}<section class="atlas-section full" data-area="capacity">{@render head('capacity', 'Accounts and Machines')}
      {#each ['wide', 'phone'] as size (size)}<div class="capacity-frame {size}"><Capacity data={ATLAS_MACHINES} limits={limits(ATLAS_LIMITS)} sessions={hosts} now={ATLAS_NOW} open={noop} /></div>{/each}
    </section>{/if}
    {#if visible('stack')}<section class="atlas-section full" data-area="stack">{@render head('stack', 'First screen')}
      <div class="board-stack" style:container="stage / inline-size">
        <Decisions data={ATLAS_STACK} root={resolve('/')} open={noop} visit={noop} at={ATLAS_NOW} />
        <WorkSummary data={ATLAS_STACK} root={resolve('/')} open={noop} zoom={noop} settings={noop} />
        <Goals data={ATLAS_STACK} root={resolve('/')} open={noop} zoom={noop} enter={noop} />
        <Waiting data={ATLAS_STACK} root={resolve('/')} open={noop} zoom={noop} />
        <Products data={ATLAS_STACK} root={resolve('/')} open={noop} zoom={noop} enter={noop} />
        <Records data={ATLAS_STACK} root={resolve('/')} open={noop} />
        <Composer grouped context="atlas.request" thread={null} target={{ kind: 'main' }} outbox={none} {upload} {loadImage} label="New request" placeholder="Request…" />
      </div>
    </section>{/if}
    {#if visible('post-its')}<section class="atlas-section" data-area="post-its">{@render head('post-its', 'Post-its on a Board')}
      <div class="frame"><Whiteboard data={ATLAS} {board} selected="atlas-plain" open={noop} outbox={none} {upload} {loadImage} connected={true} pending={null} busy={false} /></div>
    </section>{/if}
    {#if visible('decisions')}<section class="atlas-section" data-area="decisions">{@render head('decisions', 'Decisions First on Level 0')}
      <div class="frame narrow">{#each ATLAS_DECISIONS as [name, data] (name)}<p class="typo-tag">{name}</p><div data-specimen={name}>{#if name === 'owed'}<Waiting {data} root={resolve('/')} open={noop} zoom={noop} />{:else}<Decisions {data} root={resolve('/')} open={noop} visit={noop} at={ATLAS_NOW} />{/if}</div>{/each}</div>
    </section>{/if}
    {#if visible('decision')}<section class="atlas-section" data-area="decision">{@render head('decision', 'Decision (Question) Card')}
      <div class="frame narrow">{#each ATLAS_QUESTION_STATES as state (state)}<p class="typo-tag">{state}</p><QuestionCard root={resolve('/')} data={ATLAS} question={atlasQuestion(state)} disabled={false} visit={noop} {loadImage} {loadEvidence} />{/each}</div>
    </section>{/if}
    {#if visible('goals')}<section class="atlas-section" data-area="goals">{@render head('goals', 'Whiteboards on Level 0 and a Goal Zoomed In')}
      <div class="frame"><Plots data={ATLAS} root={resolve('/')} repo="" open={noop} zoom={noop} /></div>
      <div class="frame"><Zoom data={ATLAS} root={resolve('/')} board={ATLAS.boards.list[0]} up={noop} selected="" open={noop} outbox={none} {upload} {loadImage} connected={true} pending={null} busy={false} /></div>
    </section>{/if}
    {#if visible('conditions')}<section class="atlas-section" data-area="conditions">{@render head('conditions', 'Condition Lines')}
      <div class="frame narrow"><Conditions data={ATLAS} /></div>
    </section>{/if}
    {#if visible('conversation')}<section class="atlas-section" data-area="conversation">{@render head('conversation', 'Messages, Written Text & Input')}
      <div class="phone-frame"><div class="phone-scroll"><Conversation root={resolve('/')} data={ATLAS} thread={decision} {send} disabled={false} {loadImage} {loadEvidence} visit={noop} /></div><Composer context="thread.atlas-decision" thread="atlas-decision" target={decision.target} {outbox} {upload} {loadImage} label="Message" placeholder="Continue this conversation…" /></div>
    </section>{/if}
    {#if visible('controls')}<section class="atlas-section" data-area="controls">{@render head('controls', 'Buttons, Chips & Notices')}
      <div class="frame narrow controls">
        <p class="typo-tag">buttons</p><div class="line"><button type="button">Write</button><button type="button" class="primary">Send</button><button type="button" disabled>Send</button><button type="button" class="toggle" class:on={pressed} aria-pressed={pressed} onclick={() => pressed = !pressed}>Overview</button><a href={resolve('/')}>Open the terminal</a></div>
        <p class="typo-tag">chips</p><div class="line"><span class="chip">Open</span><span class="chip need">Needs you</span><span class="tag">SESSION</span><span class="state-work">Written; not sent</span><span class="state-need">Reported · waiting for your judgement</span><span class="state-err">Needs attention</span><span class="state-done">Accepted</span></div>
        <p class="typo-tag">input</p><label>Access key<input type="text" placeholder="Find a conversation" /></label>
        <p class="typo-tag">notices</p><p class="banner">Main has no active receiver. Your message stays on the board until an owner connects.</p><p class="problem">The written message was not kept; it is still in its input.</p>
      </div>
    </section>{/if}
  </main>
</div>
<style>
  .capacity-frame { max-width: 100%; background: var(--bg); }.capacity-frame.phone { width: var(--width-phone); }
  .atlas-page { min-height: 100dvh; padding: var(--g8) var(--g9) var(--g13); background: var(--page); color: var(--fg); font-family: var(--mono); }
  .atlas-page.solo, .atlas-page.capture { padding: var(--g7); }.atlas-page.capture .atlas-sec-head { display: none; }
  .atlas-topbar { position: sticky; top: 0; z-index: 60; display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: var(--g5); padding: var(--g5) 0 var(--g6); margin: calc(-1 * var(--g8)) 0 var(--g9); background: var(--page); border-bottom: 1px solid var(--line); }
  .atlas-title { display: flex; flex-direction: column; gap: var(--g1); }.atlas-title strong { font-size: var(--fs-input); }.atlas-title span { font-size: var(--fs-meta); color: var(--dim); }
  .atlas-nav { display: flex; flex-wrap: wrap; gap: var(--g2); }
  .atlas-nav a, .atlas-sec-head button, .atlas-solo-bar button { padding: var(--g2) var(--g4); border-radius: var(--r); background: var(--surface); color: var(--fg-muted); font-size: var(--fs-meta); text-decoration: none; }.atlas-nav a.atlas-home { background: var(--on); color: var(--fg); }
  .atlas-solo-bar { display: flex; align-items: center; gap: var(--g4); margin-bottom: var(--g6); font-size: var(--fs-ui); color: var(--dim); }
  .atlas-grid { display: flex; flex-wrap: wrap; gap: var(--g10); align-items: flex-start; }.atlas-section { display: flex; flex-direction: column; gap: var(--g4); max-width: 100%; }.atlas-section.full { flex: 1 0 100%; }
  .atlas-sec-head { display: flex; align-items: center; justify-content: space-between; gap: var(--g5); }.atlas-sec-head h2 { margin: 0; font-size: var(--fs-body); color: var(--fg-muted); }
  .frame { display: flex; flex-direction: column; gap: var(--g8); max-width: 100%; padding: var(--g8); border-radius: 14px; border: 1px solid var(--line-strong); background: var(--bg); }.frame.narrow { width: var(--width-specimen); gap: var(--g3); }
  h3 { margin: 0 0 var(--g4); font-size: var(--fs-meta); font-weight: 600; letter-spacing: .04em; text-transform: uppercase; color: var(--dim); }
  .swatch-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(195px, 1fr)); gap: var(--g3); }.swatch-card { display: flex; align-items: center; gap: var(--g4); padding: var(--g3); border-radius: var(--r-l); background: var(--row); border: 1px solid var(--line); }.swatch-chip { flex: none; width: var(--width-swatch); height: 30px; border-radius: var(--r); border: 1px solid var(--line-strong); }.swatch-meta { min-width: 0; display: flex; flex-direction: column; gap: var(--g0); }.swatch-meta strong { font-size: var(--fs-ui); }.swatch-role { font-size: var(--fs-tag); color: var(--fg-muted); }.swatch-meta code { font-size: var(--fs-tag); color: var(--dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .typo-box { display: flex; flex-direction: column; gap: var(--g3); padding: var(--g5); border-radius: var(--r-l); background: var(--termbg); border: 1px solid var(--line); }.typo-row { display: flex; align-items: baseline; gap: var(--g5); overflow: hidden; }.typo-tag { flex: none; width: var(--width-type-label); margin: 0; font-size: var(--fs-tag); color: var(--dim); }
  .phone-frame { width: var(--width-phone); max-width: 100%; height: 500px; display: flex; flex-direction: column; border-radius: 20px; border: 1px solid var(--line-strong); background: var(--bg); overflow: hidden; }.phone-scroll { flex: 1; min-height: 0; overflow: auto; padding: var(--g3) var(--g5); }
  .controls .line { display: flex; flex-wrap: wrap; align-items: center; gap: var(--g3); }.toggle.on { background: var(--on); }
  .chip { font-size: var(--fs-meta); line-height: 15px; padding: 0 var(--g2); border: 1px solid var(--line-strong); border-radius: var(--r-l); color: var(--fg-muted); }.chip.need { color: var(--need); border-color: var(--need); font-weight: 600; }.tag { font-size: var(--fs-tag); letter-spacing: .05em; color: var(--dim); }
  .state-work, .state-need, .state-err, .state-done { font-size: var(--fs-ui); font-weight: 600; }.state-work { color: var(--fg); text-decoration: underline; }.state-need { color: var(--need); }.state-err { color: var(--err); }.state-done { color: var(--fg-muted); }
  .banner { margin: 0; padding: var(--g2) var(--g3); border-left: 3px solid var(--need); background: var(--need-bg); color: var(--need); font-size: var(--fs-ui); }.problem { margin: 0; color: var(--err); }
  @media (max-width: 650px) { .atlas-page { padding: var(--g5) var(--g5) var(--g12); }.atlas-topbar { margin-top: calc(-1 * var(--g5)); }.frame { padding: var(--g5); }.frame.narrow { width: 100%; } }
</style>
