import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { installNativeFeel, isEditableTarget } from "./native-feel";

let uninstall: (() => void) | undefined;

function install(allowInspectMenu = false): void {
  uninstall = installNativeFeel(window, { allowInspectMenu });
}

beforeEach(() => {
  document.body.innerHTML =
    '<div id="chrome">Sidebar</div><input id="field" /><textarea id="area"></textarea><div id="editor" contenteditable="true"><span id="inside">text</span></div>';
});

afterEach(() => {
  uninstall?.();
  uninstall = undefined;
  document.body.innerHTML = "";
});

function element(id: string): HTMLElement {
  const found = document.getElementById(id);
  if (found === null) {
    throw new Error(`#${id} is missing`);
  }
  return found;
}

/** Dispatches a cancelable key press on `target` and reports whether the default action was prevented. */
function pressKey(init: KeyboardEventInit, target: HTMLElement = element("chrome")): boolean {
  const event = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
  target.dispatchEvent(event);
  return event.defaultPrevented;
}

function rightClick(target: HTMLElement, shiftKey = false): boolean {
  const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, shiftKey });
  target.dispatchEvent(event);
  return event.defaultPrevented;
}

describe("native feel: keyboard", () => {
  it.each([
    { name: "F5", init: { key: "F5" } },
    { name: "Ctrl+F5", init: { key: "F5", ctrlKey: true } },
    { name: "Ctrl+R", init: { key: "r", ctrlKey: true } },
    { name: "Ctrl+Shift+R", init: { key: "R", ctrlKey: true, shiftKey: true } },
    { name: "Cmd+R", init: { key: "r", metaKey: true } },
    { name: "Alt+Left", init: { key: "ArrowLeft", altKey: true } },
    { name: "Alt+Right", init: { key: "ArrowRight", altKey: true } },
    { name: "Browser Back key", init: { key: "BrowserBack" } },
    { name: "Browser Forward key", init: { key: "BrowserForward" } },
    { name: "Ctrl+= (zoom in)", init: { key: "=", ctrlKey: true } },
    { name: "Ctrl++ (zoom in)", init: { key: "+", ctrlKey: true, shiftKey: true } },
    { name: "Ctrl+- (zoom out)", init: { key: "-", ctrlKey: true } },
    { name: "Ctrl+0 (reset zoom)", init: { key: "0", ctrlKey: true } },
    { name: "Ctrl+P (print)", init: { key: "p", ctrlKey: true } },
    { name: "Ctrl+F (find in page)", init: { key: "f", ctrlKey: true } },
    { name: "Ctrl+U (view source)", init: { key: "u", ctrlKey: true } },
  ])("blocks the browser behavior of $name", ({ init }) => {
    install();
    expect(pressKey(init)).toBe(true);
  });

  it.each([
    { name: "Ctrl+C", init: { key: "c", ctrlKey: true } },
    { name: "Ctrl+V", init: { key: "v", ctrlKey: true } },
    { name: "Ctrl+X", init: { key: "x", ctrlKey: true } },
    { name: "Ctrl+A", init: { key: "a", ctrlKey: true } },
    { name: "Ctrl+Z", init: { key: "z", ctrlKey: true } },
    { name: "R without a modifier", init: { key: "r" } },
    { name: "Left without a modifier", init: { key: "ArrowLeft" } },
    { name: "Enter", init: { key: "Enter" } },
  ])("leaves $name alone", ({ init }) => {
    install();
    expect(pressKey(init)).toBe(false);
  });

  it("keeps Alt+Left and Alt+Right for word navigation in text fields", () => {
    install();
    expect(pressKey({ key: "ArrowLeft", altKey: true }, element("field"))).toBe(false);
    expect(pressKey({ key: "ArrowRight", altKey: true }, element("area"))).toBe(false);
    expect(pressKey({ key: "ArrowLeft", altKey: true }, element("inside"))).toBe(false);
  });

  it("blocks reload in text fields too", () => {
    install();
    expect(pressKey({ key: "F5" }, element("field"))).toBe(true);
    expect(pressKey({ key: "r", ctrlKey: true }, element("area"))).toBe(true);
  });

  it("does not stop the event, so the app's own shortcuts still receive it", () => {
    install();
    let received = false;
    const listener = (): void => {
      received = true;
    };
    window.addEventListener("keydown", listener);
    pressKey({ key: "p", ctrlKey: true });
    window.removeEventListener("keydown", listener);
    expect(received).toBe(true);
  });
});

describe("native feel: context menu", () => {
  it("blocks the webview's context menu on the app's chrome", () => {
    install();
    expect(rightClick(element("chrome"))).toBe(true);
  });

  it("keeps the text menu in text fields and editable content", () => {
    install();
    expect(rightClick(element("field"))).toBe(false);
    expect(rightClick(element("area"))).toBe(false);
    expect(rightClick(element("inside"))).toBe(false);
  });

  it("opens the inspect menu with Shift only when allowed (development builds)", () => {
    install(true);
    expect(rightClick(element("chrome"), true)).toBe(false);
    expect(rightClick(element("chrome"), false)).toBe(true);
  });

  it("blocks Shift + right-click in release builds", () => {
    install(false);
    expect(rightClick(element("chrome"), true)).toBe(true);
  });
});

describe("native feel: zoom, mouse navigation and drops", () => {
  it("blocks Ctrl + wheel and touchpad pinch zoom", () => {
    install();
    const zoom = new WheelEvent("wheel", { bubbles: true, cancelable: true, ctrlKey: true });
    const scroll = new WheelEvent("wheel", { bubbles: true, cancelable: true });
    element("chrome").dispatchEvent(zoom);
    element("chrome").dispatchEvent(scroll);
    expect(zoom.defaultPrevented).toBe(true);
    expect(scroll.defaultPrevented).toBe(false);
  });

  it("blocks the mouse's back and forward buttons", () => {
    install();
    for (const button of [3, 4]) {
      const event = new MouseEvent("mouseup", { bubbles: true, cancelable: true, button });
      element("chrome").dispatchEvent(event);
      expect(event.defaultPrevented).toBe(true);
    }
    const primary = new MouseEvent("mouseup", { bubbles: true, cancelable: true, button: 0 });
    element("chrome").dispatchEvent(primary);
    expect(primary.defaultPrevented).toBe(false);
  });

  it("stops a dropped file from replacing the app", () => {
    install();
    for (const type of ["dragover", "drop"]) {
      const event = new Event(type, { bubbles: true, cancelable: true });
      element("chrome").dispatchEvent(event);
      expect(event.defaultPrevented).toBe(true);
    }
  });

  it("removes every handler when uninstalled", () => {
    install(false);
    uninstall?.();
    uninstall = undefined;
    expect(pressKey({ key: "F5" })).toBe(false);
    expect(rightClick(element("chrome"))).toBe(false);
    const zoom = new WheelEvent("wheel", { bubbles: true, cancelable: true, ctrlKey: true });
    element("chrome").dispatchEvent(zoom);
    expect(zoom.defaultPrevented).toBe(false);
    const drop = new Event("drop", { bubbles: true, cancelable: true });
    element("chrome").dispatchEvent(drop);
    expect(drop.defaultPrevented).toBe(false);
  });
});

describe("isEditableTarget", () => {
  it("recognizes inputs, text areas and editable content", () => {
    expect(isEditableTarget(element("field"))).toBe(true);
    expect(isEditableTarget(element("area"))).toBe(true);
    expect(isEditableTarget(element("editor"))).toBe(true);
    expect(isEditableTarget(element("inside"))).toBe(true);
    expect(isEditableTarget(element("chrome"))).toBe(false);
    expect(isEditableTarget(null)).toBe(false);
  });
});
