// Puts text that comes from Rust on the clipboard (T3.6, ADR-0034).

/**
 * Copies the text that `text` gives. The clipboard is asked at once, with the promise: a webview may refuse it once
 * the user's click or key press is over, which it can be when the text comes. A failure of `text` is thrown as it is.
 * A webview that cannot write a promise gets the text when it is there.
 */
export async function copyWhenReady(text: Promise<string>): Promise<void> {
  if (typeof ClipboardItem === "undefined") {
    await navigator.clipboard.writeText(await text);
    return;
  }
  const item = new ClipboardItem({
    "text/plain": text.then((value) => new Blob([value], { type: "text/plain" })),
  });
  try {
    await navigator.clipboard.write([item]);
  } catch (error: unknown) {
    // The clipboard reports only that it got nothing; the reason is in the promise.
    await text;
    throw error;
  }
}
