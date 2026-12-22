<script lang="ts">
  import type { Snippet } from 'svelte';
  import ComposerFrame from './ComposerFrame.svelte';
  import AnswerInput from './AnswerInput.svelte';
  import HideKeyboard from './HideKeyboard.svelte';
  import Notice from './Notice.svelte';
  import { pressed } from './workspace.ts';
  import { decisionDock, type DecisionAnswer } from './decision-answer.svelte.ts';
  let { model, loadImage, thread = true, turn, written }: { model: DecisionAnswer; loadImage: (id: string) => Promise<string>; thread?: boolean; turn?: Snippet; written?: () => void } = $props();
  const dock = decisionDock();
  let open = $state(false);
  $effect(() => { model.keyboard = open; return () => { model.keyboard = false; }; });
  let files: HTMLInputElement;
  function keyed(e: KeyboardEvent) {
    const action = pressed(e);
    if (action === 'nothing') return;
    e.preventDefault();
    if (action === 'write') { if (dock) void model.writeDown(dock.outbox()).then(kept => { if (kept) written?.(); }); }
    else if (dock) void model.sendAll(dock.outbox());
    else if (!model.cannotPost) void model.postComment(false);
  }
  const plus = 'M12 5v14M5 12h14';
</script>
<ComposerFrame label="Decision answer" {thread} {open} decision submit={() => { if (model.over) return; model.input?.flush(); void model.respond(model.answer); }}>
  {#snippet top()}{@render turn?.()}{/snippet}
  {#snippet field()}
    <AnswerInput bind:this={model.input} bind:value={model.answer} bind:composing={model.composing} bind:draft={model.draft} bind:open label="Your answer" placeholder="Your opinion (optional)" rows={1} controls={false} editorClass="text" fieldClass="main-field" onpaste={model.paste} onkeydown={keyed} />
  {/snippet}
  {#snippet between()}
    {#if model.uploading}<Notice id="composer-uploading" class="composer-uploading">Uploading image {model.uploadIndex} of {model.uploadTotal}…</Notice>{/if}
    {#if model.images.length}<div class="thumbs">{#each model.images as image, index}<span class="thumb">{#await loadImage(image.id)}…{:then url}<img src={url} alt="Attached" />{:catch}<Notice id="image-unavailable-inline" tag="span" class="muted">Image unavailable</Notice>{/await}<button type="button" class="unattach" aria-label="Remove attached image" onclick={() => model.images = model.images.filter((_, i) => i !== index)}><span>×</span></button></span>{/each}</div>{/if}
  {/snippet}
  {#snippet row()}
    <input bind:this={files} type="file" accept="image/png,image/jpeg,image/gif,image/webp" multiple tabindex="-1" aria-label="Attach images to the answer" onchange={() => { void model.attach([...files.files ?? []]); files.value = ''; }} />
    <button type="button" class="attach" aria-label="Attach an image to the answer" title={model.uploading ? 'Uploading image…' : 'Attach an image'} disabled={model.uploading} onclick={() => files.click()}><span aria-hidden="true">{#if model.uploading}…{:else}<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d={plus} /></svg>{/if}</span></button>
    {#if open}<HideKeyboard onclick={() => model.input?.hide()} />{/if}
    <button type="button" class="labeled opinion" disabled={model.cannotPost} onclick={() => void model.postComment(true)}>Note only</button>
    <button type="button" class="labeled" disabled={model.cannotPost} onclick={() => void model.postComment(false)}>Comment</button>
    <button type="submit" class="send labeled" aria-label="Send answer ↗" disabled={model.cannotPost || model.over}>Answer ↗</button>
  {/snippet}
  {#snippet after()}
    {#if model.over}<Notice id="question-closed-while-writing" class="muted">This decision is no longer open. What you write here can go to main as a comment.</Notice>{/if}
    {#if model.problem}<Notice id="question-problem" class="problem">{model.problem}</Notice>{/if}
  {/snippet}
</ComposerFrame>
