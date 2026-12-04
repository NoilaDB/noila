// Native feel (MASTER.md §4.1): the webview must not behave like a browser tab.
// Tauri already turns off WebView2's browser shortcuts and zoom keys on Windows (tauri.conf.json:
// `browserAcceleratorKeys`, `zoomHotkeysEnabled`). These handlers cover the same behaviors on every platform.
// They only call `preventDefault`, never `stopPropagation`, so the app's own shortcuts still see each event.
// Text selection on chrome is turned off in index.css.

export interface NativeFeelOptions {
  /**
   * Development builds only: Shift + right-click opens the webview's own menu, which has "Inspect".
   * Release builds have no developer tools.
   */
  allowInspectMenu: boolean;
}

/** Elements where typing happens. They keep the webview's text menu (cut, copy, paste) and text navigation keys. */
export function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) {
    return false;
  }
  if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) {
    return true;
  }
  return target.closest('[contenteditable=""], [contenteditable="true"]') !== null;
}

// Keys that reload, navigate, zoom, print, find in page, open files or windows, or save the page.
// With Ctrl (Windows, Linux) or Cmd (macOS). Clipboard, undo and select-all keys are not in the list.
const BROWSER_SHORTCUT_KEYS = new Set([
  "r", // reload
  "p", // print
  "f", // find in page
  "g", // find next
  "o", // open a file in the webview
  "s", // save the page
  "u", // view source
  "n", // new window
  "t", // new tab
  "j", // downloads
  "h", // history
  "+", // zoom in
  "=", // zoom in
  "-", // zoom out
  "_", // zoom out
  "0", // reset zoom
]);

const BROWSER_KEYS = new Set([
  "F5", // reload
  "F3", // find next
  "BrowserBack",
  "BrowserForward",
  "BrowserRefresh",
  "BrowserHome",
  "BrowserSearch",
  "BrowserFavorites",
  "BrowserStop",
]);

/** Whether a key press would trigger a browser behavior instead of an app action. */
export function isBrowserShortcut(event: KeyboardEvent): boolean {
  if (BROWSER_KEYS.has(event.key)) {
    return true;
  }
  const modifier = event.ctrlKey || event.metaKey;
  if (modifier && !event.altKey && BROWSER_SHORTCUT_KEYS.has(event.key.toLowerCase())) {
    return true;
  }
  // Alt + Left or Right is back or forward, except in a text field, where macOS uses it to move by word.
  if (
    event.altKey &&
    !modifier &&
    (event.key === "ArrowLeft" || event.key === "ArrowRight") &&
    !isEditableTarget(event.target)
  ) {
    return true;
  }
  return false;
}

/** Installs the handlers on `target` and returns a function that removes them again. */
export function installNativeFeel(target: Window, options: NativeFeelOptions): () => void {
  const onContextMenu = (event: MouseEvent): void => {
    if (isEditableTarget(event.target)) {
      return;
    }
    if (options.allowInspectMenu && event.shiftKey) {
      return;
    }
    event.preventDefault();
  };

  const onKeyDown = (event: KeyboardEvent): void => {
    if (isBrowserShortcut(event)) {
      event.preventDefault();
    }
  };

  // Ctrl + wheel and touchpad pinch zoom the page.
  const onWheel = (event: WheelEvent): void => {
    if (event.ctrlKey) {
      event.preventDefault();
    }
  };

  // The mouse's back and forward buttons navigate.
  const onMouseButton = (event: MouseEvent): void => {
    if (event.button === 3 || event.button === 4) {
      event.preventDefault();
    }
  };

  // A file dropped on the window would replace the app with that file. Drop targets that accept files
  // handle the events themselves before they reach the window.
  const onDragOver = (event: DragEvent): void => {
    event.preventDefault();
    if (event.dataTransfer) {
      event.dataTransfer.dropEffect = "none";
    }
  };
  const onDrop = (event: DragEvent): void => {
    event.preventDefault();
  };

  const nonPassive: AddEventListenerOptions = { passive: false };
  target.addEventListener("contextmenu", onContextMenu);
  target.addEventListener("keydown", onKeyDown);
  target.addEventListener("wheel", onWheel, nonPassive);
  target.addEventListener("mousedown", onMouseButton);
  target.addEventListener("mouseup", onMouseButton);
  target.addEventListener("dragover", onDragOver);
  target.addEventListener("drop", onDrop);

  return () => {
    target.removeEventListener("contextmenu", onContextMenu);
    target.removeEventListener("keydown", onKeyDown);
    target.removeEventListener("wheel", onWheel, nonPassive);
    target.removeEventListener("mousedown", onMouseButton);
    target.removeEventListener("mouseup", onMouseButton);
    target.removeEventListener("dragover", onDragOver);
    target.removeEventListener("drop", onDrop);
  };
}
