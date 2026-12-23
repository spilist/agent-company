const silenceSeconds = 10;

export function bySilence() {
  const controller = new AbortController(), ended = new AbortController();
  let quiet = 0;
  const heard = () => { quiet = 0; };
  const ticks = setInterval(() => { if (document.hidden) heard(); else if (++quiet >= silenceSeconds) controller.abort(new DOMException('The workspace stopped answering.', 'TimeoutError')); }, 1000);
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
