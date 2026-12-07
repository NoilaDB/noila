// Stand-ins for browser APIs that jsdom lacks. They provide only what the UI libraries call.
// Tests import `setSystemDark` from here; src/test-setup.ts installs the stubs before every test file.

import { vi } from "vitest";

class ResizeObserverStub implements ResizeObserver {
  observe(): void {
    // jsdom has no layout, so there are no size changes to report.
  }
  unobserve(): void {
    // Nothing is observed.
  }
  disconnect(): void {
    // Nothing is observed.
  }
}

const DARK_QUERY = "(prefers-color-scheme: dark)";
const darkListeners = new Set<(event: MediaQueryListEvent) => void>();
let systemDark = false;

/** Sets the system color scheme that `matchMedia` reports, and notifies the listeners. */
export function setSystemDark(dark: boolean): void {
  systemDark = dark;
  for (const listener of darkListeners) {
    listener({ matches: dark, media: DARK_QUERY } as MediaQueryListEvent);
  }
}

export function resetSystemDark(): void {
  systemDark = false;
  darkListeners.clear();
}

/** The number of listeners waiting for system color scheme changes. */
export function systemDarkListenerCount(): number {
  return darkListeners.size;
}

function matchMediaStub(query: string): MediaQueryList {
  const isDarkQuery = query === DARK_QUERY;
  const list = {
    get matches() {
      return isDarkQuery && systemDark;
    },
    media: query,
    onchange: null,
    addEventListener: (_type: string, listener: (event: MediaQueryListEvent) => void) => {
      if (isDarkQuery) {
        darkListeners.add(listener);
      }
    },
    removeEventListener: (_type: string, listener: (event: MediaQueryListEvent) => void) => {
      darkListeners.delete(listener);
    },
    addListener: () => undefined,
    removeListener: () => undefined,
    dispatchEvent: () => false,
  };
  return list as unknown as MediaQueryList;
}

/**
 * jsdom's <dialog> has no `showModal` or `close`. These set the `open` attribute, as the browser does, and
 * `close` fires the "close" event. The top layer and the backdrop are not modeled.
 */
function stubDialog(): void {
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
    this.setAttribute("open", "");
  };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) {
    if (this.hasAttribute("open")) {
      this.removeAttribute("open");
      this.dispatchEvent(new Event("close"));
    }
  };
}

export function installStubs(): void {
  vi.stubGlobal("ResizeObserver", ResizeObserverStub);
  vi.stubGlobal("matchMedia", matchMediaStub);
  stubDialog();
}
