// A terminal: what xterm's own programs expect of one, as far as shells, editors and `top` use it.

const COLORS = ["#1c2127", "#ff6b6b", "#4fd18b", "#e6b450", "#6aa7ff", "#c792ea", "#4cc9d9", "#d7dde4", "#5b6672", "#ff8f8f", "#7be3aa", "#f4ce7d", "#93c0ff", "#dcb3f5", "#83dfea", "#ffffff"];
const color = (n) => {
  if (n < 16) return COLORS[n];
  if (n > 231) { const v = 8 + 10 * (n - 232); return `rgb(${v},${v},${v})`; }
  const of = (v) => (v ? 55 + 40 * v : 0);
  return `rgb(${of(Math.floor((n - 16) / 36))},${of(Math.floor((n - 16) / 6) % 6)},${of((n - 16) % 6)})`;
};
const PLAIN = { fg: null, bg: null, bold: false, dim: false, under: false, turned: false };
/** How wide a letter is: two columns for the wide ones, none for those that sit on the one before. */
const wide = (code) => (code < 0x300 ? 1 : /\p{Mn}|\p{Me}|\p{Cf}/u.test(String.fromCodePoint(code)) ? 0
  : (code >= 0x1100 && code <= 0x115f) || (code >= 0x2e80 && code <= 0xa4cf) || (code >= 0xac00 && code <= 0xd7a3) || (code >= 0xf900 && code <= 0xfaff) || (code >= 0xfe30 && code <= 0xfe6f) || (code >= 0xff00 && code <= 0xff60) || (code >= 0x1f300 && code <= 0x1faff) ? 2 : 1);

export class Terminal {
  /** `typed` is told the bytes of what is typed, `resized` the new size in columns and rows. */
  constructor(element, { typed, resized = () => {}, label = "Terminal", history = 2000 }) {
    Object.assign(this, { element, typed, resized, history });
    element.classList.add("terminal");
    this.lines = document.createElement("div");
    this.lines.className = "lines";
    this.keys = document.createElement("textarea");
    Object.assign(this.keys, { autocapitalize: "off", autocomplete: "off", spellcheck: false });
    this.keys.setAttribute("autocorrect", "off");
    this.keys.setAttribute("aria-label", label);
    element.append(this.lines, this.keys);
    this.decoder = new TextDecoder();
    this.columns = 80;
    this.rows = 24;
    this.style = PLAIN;
    this.past = [];
    this.screen = this.blank();
    Object.assign(this, { x: 0, y: 0, top: 0, bottom: this.rows - 1, shown: true, wraps: true, saved: null, other: null, wrapping: false, sequence: "", drawing: false, application: false, pasting: false, dirty: true, graphics: false });
    this.listen();
    new ResizeObserver(() => this.fit()).observe(element);
    this.fit();
  }

  blank() { return Array.from({ length: this.rows }, () => []); }
  focus() { this.keys.focus({ preventScroll: true }); }

  fit() {
    const probe = document.createElement("span");
    probe.textContent = "0".repeat(50);
    this.lines.append(probe);
    const box = probe.getBoundingClientRect(), style = getComputedStyle(this.lines);
    probe.remove();
    if (!box.width) return;
    const room = this.element.getBoundingClientRect(), side = parseFloat(style.paddingLeft) * 2;
    const columns = Math.max(20, Math.floor((room.width - side - 2) / (box.width / 50))), rows = Math.max(6, Math.floor((room.height - side) / parseFloat(style.lineHeight)));
    if (columns === this.columns && rows === this.rows) return;
    while (this.screen.length > rows) {
      if (this.y < this.screen.length - 1) this.screen.pop();
      else { const line = this.screen.shift(); if (!this.other) this.past.push(line); this.y--; }
    }
    while (this.screen.length < rows) this.screen.push([]);
    Object.assign(this, { columns, rows, top: 0, bottom: rows - 1, x: Math.min(this.x, columns - 1), y: Math.max(0, Math.min(this.y, rows - 1)) });
    this.resized({ columns, rows });
    this.show();
  }

  listen() {
    const encoder = new TextEncoder();
    const send = (text) => { this.typed(encoder.encode(text)); this.stick = true; this.show(); };
    const paste = (text) => send(this.pasting ? `\x1b[200~${text}\x1b[201~` : text.replace(/\r?\n/g, "\r"));
    this.send = send;
    this.element.addEventListener("mouseup", () => { if (getSelection().isCollapsed) this.focus(); });
    this.keys.addEventListener("focus", () => this.element.classList.add("focused"));
    this.keys.addEventListener("blur", () => this.element.classList.remove("focused"));
    this.keys.addEventListener("input", (event) => { if (event.isComposing) return; if (this.keys.value) send(this.keys.value.replace(/\n/g, "\r")); this.keys.value = ""; });
    this.keys.addEventListener("compositionend", () => { if (this.keys.value) send(this.keys.value); this.keys.value = ""; });
    this.keys.addEventListener("paste", (event) => { paste(event.clipboardData.getData("text")); event.preventDefault(); });
    this.keys.addEventListener("keydown", (event) => {
      if (event.isComposing || event.metaKey) return;
      const { key, ctrlKey: ctrl, altKey: alt, shiftKey: shift } = event;
      if (ctrl && shift && "cCvV".includes(key)) return;
      const arrow = { ArrowUp: "A", ArrowDown: "B", ArrowRight: "C", ArrowLeft: "D", Home: "H", End: "F" }[key];
      const by = 1 + (shift ? 1 : 0) + (alt ? 2 : 0) + (ctrl ? 4 : 0);
      let text = { Enter: "\r", Backspace: "\x7f", Tab: shift ? "\x1b[Z" : "\t", Escape: "\x1b", Delete: "\x1b[3~", Insert: "\x1b[2~", PageUp: "\x1b[5~", PageDown: "\x1b[6~", F1: "\x1bOP", F2: "\x1bOQ", F3: "\x1bOR", F4: "\x1bOS", F5: "\x1b[15~", F6: "\x1b[17~", F7: "\x1b[18~", F8: "\x1b[19~", F9: "\x1b[20~", F10: "\x1b[21~", F11: "\x1b[23~", F12: "\x1b[24~" }[key];
      if (arrow) text = by > 1 ? `\x1b[1;${by}${arrow}` : (this.application ? "\x1bO" : "\x1b[") + arrow;
      else if (ctrl && !alt && key.length === 1) { const code = key.toUpperCase().charCodeAt(0); if (key === " " || (code >= 64 && code < 96)) text = String.fromCharCode(code & 31); }
      else if (alt && !ctrl && key.length === 1 && /^[\x20-\x7e]$/.test(key)) text = "\x1b" + key;
      if (text) { send(text); event.preventDefault(); }
    });
  }

  write(bytes) {
    for (const char of this.decoder.decode(bytes, { stream: true })) this.put(char);
    this.show();
  }

  line(y) { return this.screen[y] ?? (this.screen[y] = []); }

  scroll(by) {
    for (; by > 0; by--) {
      const [line] = this.screen.splice(this.top, 1);
      if (this.top === 0 && !this.other) { this.past.push(line); if (this.past.length > this.history) this.past.shift(); }
      this.screen.splice(this.bottom, 0, []);
    }
    for (; by < 0; by++) { this.screen.splice(this.bottom, 1); this.screen.splice(this.top, 0, []); }
  }

  down() { if (this.y === this.bottom) this.scroll(1); else if (this.y < this.rows - 1) this.y++; }

  put(char) {
    if (this.sequence) {
      this.sequence += char;
      const done = this.sequence[1] === "[" ? /^\x1b\[[\x30-\x3f]*[\x20-\x2f]*[\x40-\x7e]$/.test(this.sequence)
        : this.sequence[1] === "]" || this.sequence[1] === "P" ? /(\x07|\x1b\\)$/.test(this.sequence) : /^\x1b[ -/]*[0-~]$/.test(this.sequence);
      if (done || this.sequence.length > 4096) { const whole = this.sequence; this.sequence = ""; if (done) this.obey(whole); }
      return;
    }
    const code = char.codePointAt(0);
    if (char === "\x1b") this.sequence = char;
    else if (char === "\r") { this.x = 0; this.wrapping = false; }
    else if (char === "\n" || char === "\v" || char === "\f") { this.down(); this.wrapping = false; }
    else if (char === "\b") { this.x = Math.max(0, this.x - 1); this.wrapping = false; }
    else if (char === "\t") this.x = Math.min(this.columns - 1, (this.x | 7) + 1);
    else if (char === "\x0e") this.graphics = true;
    else if (char === "\x0f") this.graphics = false;
    else if (code >= 32 && code !== 127) {
      const width = wide(code);
      if (!width) { const cell = this.line(this.y)[Math.max(0, this.x - 1)]; if (cell) cell.char += char; return; }
      if (this.wrapping || this.x + width > this.columns) { if (this.wraps) { this.x = 0; this.down(); } this.wrapping = false; }
      if (this.graphics || this.g0) char = "◆▒␉␌␍␊°±␤␋┘┐┌└┼⎺⎻─⎼⎽├┤┴┬│≤≥π≠£·"[code - 96] ?? char;
      const line = this.line(this.y);
      while (line.length < this.x) line.push({ char: " ", style: PLAIN });
      line[this.x] = { char, style: this.style };
      if (width === 2) line[this.x + 1] = { char: "", style: this.style };
      this.x += width;
      if (this.x >= this.columns) { this.x = this.columns - 1; this.wrapping = true; }
    }
  }

  clear(y, from, until) {
    const line = this.line(y);
    if (until >= this.columns && !this.style.bg) { line.length = Math.min(line.length, from); return; }
    for (let x = from; x < Math.min(until, this.columns); x++) { while (line.length < x) line.push({ char: " ", style: PLAIN }); line[x] = { char: " ", style: { ...PLAIN, bg: this.style.bg } }; }
  }

  obey(sequence) {
    const kind = sequence[1];
    if (kind === "]" || kind === "P") return;
    if (kind !== "[") {
      if (kind === "7") this.saved = { x: this.x, y: this.y, style: this.style };
      else if (kind === "8" && this.saved) Object.assign(this, this.saved);
      else if (kind === "M") { if (this.y === this.top) this.scroll(-1); else this.y--; }
      else if (kind === "D") this.down();
      else if (kind === "E") { this.x = 0; this.down(); }
      else if (kind === "(") this.g0 = sequence[2] === "0";
      else if (kind === "c") { this.screen = this.blank(); Object.assign(this, { x: 0, y: 0, style: PLAIN, top: 0, bottom: this.rows - 1 }); }
      return;
    }
    const last = sequence.at(-1), hidden = sequence[2] === "?" , inner = sequence.slice(hidden || ">!".includes(sequence[2]) ? 3 : 2, -1);
    const numbers = inner.split(/[;:]/).map((text) => (text === "" ? null : parseInt(text, 10)));
    const n = Math.max(1, numbers[0] ?? 1), at = numbers[0] ?? 0;
    this.wrapping = this.wrapping && last === "m";
    const held = (y) => Math.max(0, Math.min(this.rows - 1, y)), kept = (x) => Math.max(0, Math.min(this.columns - 1, x));
    if (sequence[2] === ">") { if (last === "c") this.typed(new TextEncoder().encode("\x1b[>0;10;1c")); return; }
    switch (last) {
      case "A": this.y = Math.max(this.y >= this.top ? this.top : 0, this.y - n); break;
      case "B": case "e": this.y = Math.min(this.y <= this.bottom ? this.bottom : this.rows - 1, this.y + n); break;
      case "C": case "a": this.x = kept(this.x + n); break;
      case "D": this.x = kept(this.x - n); break;
      case "E": this.y = held(this.y + n); this.x = 0; break;
      case "F": this.y = held(this.y - n); this.x = 0; break;
      case "G": case "`": this.x = kept(n - 1); break;
      case "d": this.y = held(n - 1); break;
      case "H": case "f": this.y = held(n - 1); this.x = kept((numbers[1] ?? 1) - 1); break;
      case "J":
        if (at === 0) { this.clear(this.y, this.x, this.columns); for (let y = this.y + 1; y < this.rows; y++) this.clear(y, 0, this.columns); }
        if (at === 1) { this.clear(this.y, 0, this.x + 1); for (let y = 0; y < this.y; y++) this.clear(y, 0, this.columns); }
        if (at >= 2) for (let y = 0; y < this.rows; y++) this.clear(y, 0, this.columns);
        if (at === 3) this.past = [];
        break;
      case "K": this.clear(this.y, at === 0 ? this.x : 0, at === 1 ? this.x + 1 : this.columns); break;
      case "L": if (this.y >= this.top && this.y <= this.bottom) for (let i = 0; i < n; i++) { this.screen.splice(this.bottom, 1); this.screen.splice(this.y, 0, []); } break;
      case "M": if (this.y >= this.top && this.y <= this.bottom) for (let i = 0; i < n; i++) { this.screen.splice(this.y, 1); this.screen.splice(this.bottom, 0, []); } break;
      case "P": this.line(this.y).splice(this.x, n); break;
      case "@": { const line = this.line(this.y); if (line.length > this.x) { line.splice(this.x, 0, ...Array.from({ length: n }, () => ({ char: " ", style: this.style }))); line.length = Math.min(line.length, this.columns); } break; }
      case "X": this.clear(this.y, this.x, this.x + n); break;
      case "S": this.scroll(n); break;
      case "T": this.scroll(-n); break;
      case "r": this.top = held((numbers[0] ?? 1) - 1); this.bottom = held((numbers[1] ?? this.rows) - 1); if (this.top >= this.bottom) { this.top = 0; this.bottom = this.rows - 1; } this.x = this.y = 0; break;
      case "s": this.saved = { x: this.x, y: this.y, style: this.style }; break;
      case "u": if (this.saved) Object.assign(this, this.saved); break;
      case "n": if (at === 6) this.typed(new TextEncoder().encode(`\x1b[${this.y + 1};${this.x + 1}R`)); if (at === 5) this.typed(new TextEncoder().encode("\x1b[0n")); break;
      case "c": this.typed(new TextEncoder().encode("\x1b[?62;22c")); break;
      case "h": case "l": if (hidden) numbers.forEach((which) => this.mode(which, last === "h")); break;
      case "m": this.paint(numbers); break;
    }
  }

  mode(which, on) {
    if (which === 1) this.application = on;
    if (which === 7) this.wraps = on;
    if (which === 25) this.shown = on;
    if (which === 2004) this.pasting = on;
    if (which === 1049 || which === 47 || which === 1047) {
      if (on && !this.other) { this.other = { screen: this.screen, x: this.x, y: this.y, style: this.style }; this.screen = this.blank(); }
      else if (!on && this.other) { const { screen, ...rest } = this.other; Object.assign(this, rest); this.screen = screen; while (this.screen.length < this.rows) this.screen.push([]); this.screen.length = this.rows; this.y = Math.min(this.y, this.rows - 1); this.other = null; }
      this.top = 0;
      this.bottom = this.rows - 1;
    }
  }

  paint(numbers) {
    const style = { ...this.style };
    for (let i = 0; i < numbers.length; i++) {
      const n = numbers[i] ?? 0;
      if (n === 0) Object.assign(style, PLAIN);
      else if (n === 1) style.bold = true;
      else if (n === 2) style.dim = true;
      else if (n === 4) style.under = true;
      else if (n === 7) style.turned = true;
      else if (n === 22) style.bold = style.dim = false;
      else if (n === 24) style.under = false;
      else if (n === 27) style.turned = false;
      else if (n >= 30 && n < 38) style.fg = COLORS[n - 30];
      else if (n >= 40 && n < 48) style.bg = COLORS[n - 40];
      else if (n >= 90 && n < 98) style.fg = COLORS[n - 82];
      else if (n >= 100 && n < 108) style.bg = COLORS[n - 92];
      else if (n === 39) style.fg = null;
      else if (n === 49) style.bg = null;
      else if (n === 38 || n === 48) {
        const which = n === 38 ? "fg" : "bg";
        if (numbers[i + 1] === 5) { style[which] = color(numbers[i + 2] ?? 0); i += 2; }
        else if (numbers[i + 1] === 2) { style[which] = `rgb(${numbers[i + 2] ?? 0},${numbers[i + 3] ?? 0},${numbers[i + 4] ?? 0})`; i += 4; }
      }
    }
    this.style = style;
  }

  show() {
    if (this.drawing) return;
    this.drawing = true;
    requestAnimationFrame(() => { this.drawing = false; this.draw(); });
  }

  draw() {
    const element = this.element, low = this.stick || element.scrollTop + element.clientHeight >= element.scrollHeight - 8;
    this.stick = false;
    const lines = this.other ? this.screen : [...this.past, ...this.screen], cursor = lines.length - this.rows + this.y;
    while (this.lines.children.length > lines.length) this.lines.lastChild.remove();
    lines.forEach((line, index) => {
      let row = this.lines.children[index];
      if (!row) { row = document.createElement("div"); this.lines.append(row); }
      const here = this.shown && index === cursor;
      // Only lines that changed are built again.
      let mark = here ? `${this.x}|` : "";
      for (const cell of line) mark += cell ? cell.char + (cell.style === PLAIN ? "" : JSON.stringify(cell.style)) : " ";
      if (row.mark === mark) return;
      row.mark = mark;
      row.textContent = "";
      const cells = here && line.length <= this.x ? [...line, ...Array.from({ length: this.x + 1 - line.length }, () => null)] : line;
      let run = null, text = "", span;
      const flush = () => { if (span) span.textContent = text; text = ""; };
      cells.forEach((cell, x) => {
        const style = cell?.style ?? PLAIN, at = here && x === this.x;
        if (style !== run || at || span?.cursor) {
          flush();
          span = document.createElement("span");
          span.cursor = at;
          if (at) span.className = "cursor";
          const [fg, bg] = style.turned ? [style.bg ?? "var(--paper)", style.fg ?? "var(--ink)"] : [style.fg, style.bg];
          if (fg) span.style.color = fg;
          if (bg) span.style.background = bg;
          if (style.bold) span.style.fontWeight = 700;
          if (style.dim) span.style.opacity = 0.65;
          if (style.under) span.style.textDecoration = "underline";
          row.append(span);
          run = style;
        }
        text += cell?.char ?? " ";
      });
      flush();
      if (!row.childNodes.length) row.append("\u200b");
    });
    if (low) element.scrollTop = element.scrollHeight;
  }
}
