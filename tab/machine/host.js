// The worker's side of machine/host.h: Emscripten links these into the module, which finds the real work in Module.
addToLibrary({
  host_piece: (part, piece, into) => Module.piece(part, piece, into),
  // The machine's time stands still while it waits for a piece: its timers must not all come due meanwhile.
  host_now: () => performance.now() - Module.stood,
  host_time: () => Date.now(),
  host_said: (at, size) => Module.said(HEAPU8.slice(at, at + size)),
  host_frame: (at, size) => Module.frame?.(HEAPU8.slice(at, at + size)),
  host_stream: (port, what, at, size) => Module.stream?.(port, what, HEAPU8.slice(at, at + size)),
  host_note__deps: ["$UTF8ToString"],
  host_note: (at) => Module.note?.(UTF8ToString(at)),
  host_failed__deps: ["$UTF8ToString"],
  host_failed: (at) => { throw new Error(UTF8ToString(at)); },
  host_random: (at, size) => { crypto.getRandomValues(HEAPU8.subarray(at, at + size)); },
});
