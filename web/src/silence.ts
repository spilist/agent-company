const silenceSeconds = 10;

export function bySilence() {
  const controller = new AbortController();
  let quiet = 0, at = Date.now();
  const heard = () => { quiet = 0; at = Date.now(); };
  const ticks = setInterval(() => { if (++quiet >= silenceSeconds) controller.abort(new DOMException('The workspace stopped answering.', 'TimeoutError')); }, 1000);
  return {
    signal: controller.signal,
    done: () => clearInterval(ticks),
    asleep: () => Date.now() - at > silenceSeconds * 1000,
    async json(response: Response) {
      heard();
      if (!response.body) return response.json();
      return new Response(response.body.pipeThrough(new TransformStream<Uint8Array, Uint8Array>({ transform(chunk, out) { heard(); out.enqueue(chunk); } }))).json();
    },
  };
}
