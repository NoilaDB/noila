import { describe, expect, it } from "vitest";
import {
  cleanHex,
  formatJson,
  hexDump,
  holdsJson,
  imageType,
  imageUrl,
  keepLineBreaks,
  MAX_DUMP_BYTES,
  mixesLineBreaks,
  spacedHex,
} from "./value-view";

describe("the JSON view", () => {
  it("puts each member on a line, and keeps numbers, escapes and repeated names as they are", () => {
    const text =
      '{"id":12345678901234567890, "n":1.50,"a":[ ],"o":{},"s":"a, {b}: \\"c\\" \\\\","l":[true,null,-1e+2],"id":1}';
    expect(formatJson(text)).toBe(
      [
        "{",
        '  "id": 12345678901234567890,',
        '  "n": 1.50,',
        '  "a": [],',
        '  "o": {},',
        '  "s": "a, {b}: \\"c\\" \\\\",',
        '  "l": [',
        "    true,",
        "    null,",
        "    -1e+2",
        "  ],",
        '  "id": 1',
        "}",
      ].join("\n"),
    );
    expect(formatJson('"text"')).toBe('"text"');
    expect(formatJson(" 7 ")).toBe("7");
  });

  it("shows no text that is not JSON", () => {
    expect(formatJson("{a: 1}")).toBeNull();
    expect(formatJson("")).toBeNull();
    expect(holdsJson('[{"a": 1}]')).toBe(true);
    expect(holdsJson("[draft] a title")).toBe(false);
    // A plain number or word is JSON too, but the text view shows it as well.
    expect(holdsJson("12")).toBe(false);
  });
});

describe("the hex views", () => {
  it("dump bytes with their offsets and their ASCII characters", () => {
    expect(hexDump("4e6f696c61000aff7e7f20414243444546")).toBe(
      [
        "00000000  4e 6f 69 6c 61 00 0a ff 7e 7f 20 41 42 43 44 45  Noila...~. ABCDE",
        `00000010  46${" ".repeat(45)}  F`,
      ].join("\n"),
    );
    expect(hexDump("")).toBe("");
  });

  it("dump only the first bytes of a long value", () => {
    const lines = hexDump("ab".repeat(MAX_DUMP_BYTES + 100)).split("\n");
    expect(lines).toHaveLength(MAX_DUMP_BYTES / 16);
    expect(lines.at(-1)?.startsWith("0000fff0  ab ab")).toBe(true);
  });

  it("read the bytes that the user wrote, whatever blanks are between them", () => {
    expect(spacedHex("00ff10")).toBe("00 ff 10");
    expect(cleanHex(spacedHex("ab".repeat(40)))).toBe("ab".repeat(40));
    expect(cleanHex("0x00FF\n 1 0 ")).toBe("00ff10");
    expect(cleanHex("")).toBe("");
    expect(cleanHex("0")).toBeNull();
    expect(cleanHex("0g")).toBeNull();
  });
});

describe("the image view", () => {
  it("knows an image by its first bytes", () => {
    expect(imageType("89504e470d0a1a0a00")).toBe("image/png");
    expect(imageType("ffd8ffe0")).toBe("image/jpeg");
    expect(imageType("474946383961")).toBe("image/gif");
    expect(imageType("524946460000000057454250")).toBe("image/webp");
    expect(imageType("524946460000000057415645")).toBeNull();
    expect(imageType("")).toBeNull();
    // An SVG image is text that can hold scripts: it is shown as its bytes.
    expect(imageType("3c737667")).toBeNull();
  });

  it("makes a data: URL of all the bytes, also of a long value", () => {
    expect(imageUrl("ffd8ff", "image/jpeg")).toBe("data:image/jpeg;base64,/9j/");
    const bytes = 30_001;
    const url = imageUrl("4e6f69".repeat(bytes / 3 + 1).slice(0, bytes * 2), "image/png");
    const decoded = atob(url.slice("data:image/png;base64,".length));
    expect(decoded).toHaveLength(bytes);
    expect(decoded.replaceAll("Noi", "")).toBe("N");
  });
});

describe("the line breaks of edited text", () => {
  it("stay CR LF when the value used only CR LF, because a text box makes them LF", () => {
    expect(keepLineBreaks("a\r\nb", "a\nb!\nc")).toBe("a\r\nb!\r\nc");
    expect(keepLineBreaks("a\nb", "a\nc")).toBe("a\nc");
    expect(keepLineBreaks("ab", "a\nb")).toBe("a\nb");
    expect(keepLineBreaks("a\r\nb\nc", "a\nb\nd")).toBe("a\nb\nd");
  });

  it("are told apart when they are mixed", () => {
    expect(mixesLineBreaks("a\r\nb\r\n")).toBe(false);
    expect(mixesLineBreaks("a\nb\n")).toBe(false);
    expect(mixesLineBreaks("a\r\nb\n")).toBe(true);
    expect(mixesLineBreaks("\na\r\n")).toBe(true);
    // A text box makes a line feed of a lone CR too.
    expect(mixesLineBreaks("a\rb")).toBe(true);
  });
});
