// A stand-in for the clipboard, which jsdom lacks: it keeps the texts that were written to it.

import { type Mock, vi } from "vitest";

class ClipboardItemStub {
  constructor(readonly items: Record<string, Promise<Blob>>) {}
}

export interface FakeClipboard {
  /** The texts written so far. */
  texts: string[];
  write: Mock<(items: ClipboardItemStub[]) => Promise<void>>;
  /** Puts it in place of the browser's clipboard, empty. */
  install: () => void;
}

export function fakeClipboard(): FakeClipboard {
  const texts: string[] = [];
  const write = vi.fn(async (items: ClipboardItemStub[]) => {
    for (const { items: types } of items) {
      const blob = await types["text/plain"]?.catch(() => {
        // As the browser does: it does not say why the promise failed.
        throw new DOMException("The clipboard got no data.", "DataError");
      });
      if (blob !== undefined) {
        texts.push(await readText(blob));
      }
    }
  });
  const writeText = (text: string) => {
    texts.push(text);
    return Promise.resolve();
  };
  return {
    texts,
    write,
    install: () => {
      texts.length = 0;
      write.mockClear();
      vi.stubGlobal("ClipboardItem", ClipboardItemStub);
      vi.stubGlobal(
        "navigator",
        Object.assign(Object.create(navigator), { clipboard: { write, writeText } }),
      );
    },
  };
}

/** jsdom's Blob has no `text()`. */
function readText(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      resolve(reader.result as string);
    };
    reader.onerror = () => {
      reject(reader.error ?? new Error("The blob cannot be read."));
    };
    reader.readAsText(blob);
  });
}
