// How the cell viewer shows a whole value (MASTER.md §7.5, T3.6, ADR-0034): JSON on several lines, bytes as a hex
// dump, and images. Bytes come from Rust as lowercase hex digits, two per byte. Nothing here changes a value.

/** The bytes that a hex dump shows; the rest of a longer value is only counted. */
export const MAX_DUMP_BYTES = 65_536;

const LINE_BYTES = 16;

/** The tokens of a JSON text: strings, punctuation, and numbers, `true`, `false` and `null`. */
const JSON_TOKENS = /"[^"\\]*(?:\\.[^"\\]*)*"|[{}[\],:]|[^\s{}[\],:"]+/g;

/**
 * `text` with one member or item per line, or `null` if it is not JSON. Only the blanks between its tokens change:
 * reading it into JavaScript values and writing them again would round a number such as 12345678901234567890.
 */
export function formatJson(text: string): string | null {
  try {
    JSON.parse(text);
  } catch {
    return null;
  }
  const tokens = text.match(JSON_TOKENS) ?? [];
  const parts: string[] = [];
  let depth = 0;
  const line = () => `\n${"  ".repeat(depth)}`;
  for (const [at, token] of tokens.entries()) {
    const before = tokens[at - 1];
    switch (token) {
      case "{":
      case "[": {
        const next = tokens[at + 1];
        parts.push(token);
        depth += 1;
        if (next !== "}" && next !== "]") {
          parts.push(line());
        }
        break;
      }
      case "}":
      case "]":
        depth -= 1;
        parts.push(before === "{" || before === "[" ? token : `${line()}${token}`);
        break;
      case ",":
        parts.push(`,${line()}`);
        break;
      case ":":
        parts.push(": ");
        break;
      default:
        parts.push(token);
    }
  }
  return parts.join("");
}

/** Whether `text` is a JSON object or array: a text column that holds one is offered the JSON view too. */
export function holdsJson(text: string): boolean {
  if (!/^\s*[{[]/.test(text)) {
    return false;
  }
  try {
    JSON.parse(text);
    return true;
  } catch {
    return false;
  }
}

/** The byte pairs of `hex`, `LINE_BYTES` to a line. */
function hexLines(hex: string): string[][] {
  const lines: string[][] = [];
  for (let at = 0; at < hex.length; at += LINE_BYTES * 2) {
    lines.push(hex.slice(at, at + LINE_BYTES * 2).match(/../g) ?? []);
  }
  return lines;
}

/** The first {@link MAX_DUMP_BYTES} of `hex`: each line's offset, its bytes, and their ASCII characters. */
export function hexDump(hex: string): string {
  return hexLines(hex.slice(0, MAX_DUMP_BYTES * 2))
    .map((pairs, line) => {
      const offset = (line * LINE_BYTES).toString(16).padStart(8, "0");
      const characters = pairs.map((pair) => {
        const code = Number.parseInt(pair, 16);
        return code >= 0x20 && code < 0x7f ? String.fromCharCode(code) : ".";
      });
      return `${offset}  ${pairs.join(" ").padEnd(LINE_BYTES * 3 - 1)}  ${characters.join("")}`;
    })
    .join("\n");
}

/** `hex` for the byte editor: a blank between bytes and a line break after each {@link LINE_BYTES}. */
export function spacedHex(hex: string): string {
  return hexLines(hex)
    .map((pairs) => pairs.join(" "))
    .join("\n");
}

/** The bytes that the user wrote, as lowercase hex without blanks and `0x`, or `null` if they are not whole bytes. */
export function cleanHex(text: string): string | null {
  const digits = text.replace(/\s+/g, "").replace(/^0x/i, "").toLowerCase();
  return digits.length % 2 === 0 && /^[0-9a-f]*$/.test(digits) ? digits : null;
}

/** The type of the image that the bytes start as, of the formats that the webview shows, or `null`. */
export function imageType(hex: string): string | null {
  if (hex.startsWith("89504e470d0a1a0a")) {
    return "image/png";
  }
  if (hex.startsWith("ffd8ff")) {
    return "image/jpeg";
  }
  if (hex.startsWith("474946383761") || hex.startsWith("474946383961")) {
    return "image/gif";
  }
  if (hex.startsWith("52494646") && hex.slice(16, 24) === "57454250") {
    return "image/webp";
  }
  return null;
}

/** An image's bytes as a `data:` URL, which the Content Security Policy allows for images. */
export function imageUrl(hex: string, type: string): string {
  const parts: string[] = [];
  // Base64 is written in groups of three bytes, so each part but the last holds a multiple of three.
  const step = 3 * 2 * 4_096;
  for (let at = 0; at < hex.length; at += step) {
    const codes = (hex.slice(at, at + step).match(/../g) ?? []).map((pair) =>
      Number.parseInt(pair, 16),
    );
    parts.push(btoa(String.fromCharCode(...codes)));
  }
  return `data:${type};base64,${parts.join("")}`;
}

/** Whether the line breaks of `text` are not all alike: a text box turns each of them into a line feed. */
export function mixesLineBreaks(text: string): boolean {
  return /\r/.test(text) && /(^|[^\r])\n|\r(?!\n)/.test(text);
}

/**
 * `edited`, from a text box, with the line breaks of `original`: a text box turns CR LF into LF, which would change
 * every line of a value of which the user edited one word.
 */
export function keepLineBreaks(original: string, edited: string): string {
  return original.includes("\r\n") && !mixesLineBreaks(original)
    ? edited.replace(/\r?\n/g, "\r\n")
    : edited;
}
