// A safe ANSI renderer for job logs (SR-01; UX §12.2; E22-03). It never makes HTML: it splits
// a line into text segments with a style (the 16 colours, bright variants, 256-colour and
// true-colour codes mapped to the nearest of the 16, bold, dim, italic, underline), which the
// viewer renders as text in spans. Every other escape sequence (cursor moves, OSC titles and
// links, …) and control character is dropped, so nothing in a log can act on the page.

export interface Segment {
  text: string;
  /** 0–15: the ANSI colour, 8–15 bright. */
  fg?: number;
  bg?: number;
  bold?: boolean;
  dim?: boolean;
  italic?: boolean;
  underline?: boolean;
}

type Style = Omit<Segment, "text">;

/** The nearest of the 16 colours to a 256-colour index. */
function from256(n: number): number {
  if (n < 16) return n;
  if (n >= 232) return n < 244 ? 8 : 7; // greys: dark grey or light grey
  // The 6×6×6 cube: each channel 0–5.
  const c = n - 16;
  const [r, g, b] = [Math.floor(c / 36), Math.floor(c / 6) % 6, c % 6] as const;
  const base = (r >= 3 ? 1 : 0) | (g >= 3 ? 2 : 0) | (b >= 3 ? 4 : 0);
  return base + (Math.max(r, g, b) >= 4 ? 8 : 0);
}

/** The nearest of the 16 colours to an RGB colour. */
function fromRgb(r: number, g: number, b: number): number {
  const base = (r > 127 ? 1 : 0) | (g > 127 ? 2 : 0) | (b > 127 ? 4 : 0);
  return base + (Math.max(r, g, b) > 200 ? 8 : 0);
}

/** Applies one SGR sequence's parameters to `style`. */
function sgr(params: number[], style: Style): Style {
  let s: Style = { ...style };
  if (!params.length) params = [0];
  for (let i = 0; i < params.length; i++) {
    const p = params[i]!;
    if (p === 0) s = {};
    else if (p === 1) s.bold = true;
    else if (p === 2) s.dim = true;
    else if (p === 3) s.italic = true;
    else if (p === 4) s.underline = true;
    else if (p === 22) s.bold = s.dim = undefined;
    else if (p === 23) s.italic = undefined;
    else if (p === 24) s.underline = undefined;
    else if (p >= 30 && p <= 37) s.fg = p - 30;
    else if (p >= 90 && p <= 97) s.fg = p - 90 + 8;
    else if (p === 39) s.fg = undefined;
    else if (p >= 40 && p <= 47) s.bg = p - 40;
    else if (p >= 100 && p <= 107) s.bg = p - 100 + 8;
    else if (p === 49) s.bg = undefined;
    else if (p === 38 || p === 48) {
      // 38;5;n or 38;2;r;g;b (and 48 for the background).
      const mode = params[i + 1];
      let colour: number | undefined;
      if (mode === 5 && params[i + 2] !== undefined) {
        colour = from256(params[i + 2]! & 255);
        i += 2;
      } else if (mode === 2 && params[i + 4] !== undefined) {
        colour = fromRgb(params[i + 2]! & 255, params[i + 3]! & 255, params[i + 4]! & 255);
        i += 4;
      } else {
        i = params.length;
      }
      if (colour !== undefined) {
        if (p === 38) s.fg = colour;
        else s.bg = colour;
      }
    }
  }
  return s;
}

const ESC = "\u001b";

/** The line's text segments, styles applied and every other escape and control dropped. */
export function parseAnsi(line: string): Segment[] {
  const out: Segment[] = [];
  let style: Style = {};
  let text = "";
  const push = () => {
    if (text) out.push({ ...style, text });
    text = "";
  };
  for (let i = 0; i < line.length; i++) {
    const c = line[i]!;
    if (c === ESC || c === "\u009b") {
      const csi = c === "\u009b" || line[i + 1] === "[";
      if (csi) {
        // CSI: parameters, then a final byte in @–~.
        let j = i + (c === ESC ? 2 : 1);
        while (j < line.length && !/[@-~]/.test(line[j]!)) j++;
        const body = line.slice(i + (c === ESC ? 2 : 1), j);
        if (line[j] === "m" && /^[\d;]*$/.test(body)) {
          push();
          style = sgr(body ? body.split(";").map((n) => Number(n) || 0) : [], style);
        }
        i = j;
        continue;
      }
      if (line[i + 1] === "]") {
        // OSC: up to BEL or ESC \ (titles, links): dropped whole.
        let j = i + 2;
        while (j < line.length && line[j] !== "\u0007" && !(line[j] === ESC && line[j + 1] === "\\")) j++;
        i = line[j] === ESC ? j + 1 : j;
        continue;
      }
      // Any other escape: the ESC and the byte after it.
      i++;
      continue;
    }
    const code = c.charCodeAt(0);
    if (c === "\t") text += "    ";
    else if (code < 32 || code === 127 || (code >= 128 && code < 160)) continue;
    else text += c;
  }
  push();
  return out;
}

/** The line without any escape sequence or control character (for search and copy). */
export function plainText(line: string): string {
  return parseAnsi(line)
    .map((s) => s.text)
    .join("");
}
