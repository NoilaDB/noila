import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakeClipboard } from "../test/clipboard";
import { copyWhenReady } from "./clipboard";

describe("copying text that is still on its way", () => {
  const clipboard = fakeClipboard();
  beforeEach(() => {
    clipboard.install();
  });
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("asks for the clipboard before the text is there", async () => {
    let give: (text: string) => void = () => undefined;
    const done = copyWhenReady(
      new Promise<string>((resolve) => {
        give = resolve;
      }),
    );
    expect(clipboard.write).toHaveBeenCalledTimes(1);
    expect(clipboard.texts).toEqual([]);
    give("a\tb");
    await done;
    expect(clipboard.texts).toEqual(["a\tb"]);
  });

  it("writes the text when it is there in a webview without ClipboardItem", async () => {
    vi.stubGlobal("ClipboardItem", undefined);
    await copyWhenReady(Promise.resolve("later"));
    expect(clipboard.write).not.toHaveBeenCalled();
    expect(clipboard.texts).toEqual(["later"]);
  });

  it("reports why there is no text, and the clipboard's own refusal", async () => {
    const reason = new Error("The value was changed.");
    await expect(copyWhenReady(Promise.reject(reason))).rejects.toBe(reason);
    const refused = new Error("not allowed");
    clipboard.write.mockRejectedValueOnce(refused);
    await expect(copyWhenReady(Promise.resolve("x"))).rejects.toBe(refused);
    expect(clipboard.texts).toEqual([]);
  });
});
