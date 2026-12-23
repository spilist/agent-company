const silenceMs = 10_000, tickMs = 1000;

export function bySilence() {
  const controller = new AbortController(), ended = new AbortController();
  let quiet = 0, at = Date.now();
  const heard = () => { quiet = 0; at = Date.now(); };
  const ticks = setInterval(() => { 
    if (document.hidden) return heard();
    quiet += Math.min(tickMs, Date.now() - at);
    at = Date.now();
    if (quiet >= silenceMs) controller.abort(new DOMException('The workspace stopped answering.', 'TimeoutError'));
  }, tickMs);
  document.addEventListener('visibilitychange', heard, { signal: ended.signal });
  return {
    signal: controller.signal,
    done: () => { clearInterval(ticks); ended.abort(); },
    async json(response: Response) {
      heard();
      if (!response.body) return response.json();
      return new Response(response.body.pipeThrough(new TransformStream<Uint8Array, Uint8Array>({ transform(chunk, out) { heard(); out.enqueue(chunk); } }))).json();
    },
  };
}
