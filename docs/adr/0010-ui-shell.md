# ADR-0010: UI shell
- Status: accepted
- Date: 2026-12-04

## Context

T1.3 builds the window layout of MASTER.md §4.1 with empty states, light, dark and system themes, an English i18n scaffold, the native-feel rules and window-state persistence. It adds the UI libraries of §5 (Tailwind CSS, shadcn/ui with Radix, Lucide, Zustand, i18next) and the Tauri window-state plugin.

The maintainer decided five questions in this session through the question dialog. The other choices below are small and reversible, so the agent made them (CLAUDE.md).

## Options considered

**shadcn/ui components** (maintainer)
- **Copy the needed components by hand, with a `NOTICE` entry** (chosen). shadcn/ui is MIT-licensed code that is meant to be copied into a project (ADR-0002). Four files were taken from commit `9c96bbc1bbcc076aa14f7cf55af1da479220f8bf`: `button.tsx`, `dropdown-menu.tsx`, `resizable.tsx` and `lib/utils.ts`. Each file header names the source and lists the changes; `NOTICE` holds the MIT text.
- **The shadcn CLI**: rejected. It fetches code from the network at run time and writes its own configuration files.
- **Our own components without shadcn/ui**: rejected. §5 names shadcn/ui.

**Where UI preferences are stored** (maintainer)
- **The webview's `localStorage`, through Zustand's `persist` middleware** (chosen). It loads synchronously, so the first render already has the saved theme and layout and the window does not flash the wrong colors. It needs no IPC permission. Only non-secret preferences are stored (R6): `theme`, `aiPanelOpen` and `layouts`, under the key `noila.ui`, version 1. Stored values of the wrong shape fall back to the defaults (`sanitizePreferences`).
- **`tauri-plugin-store`**: rejected for now. It is asynchronous, so the theme would apply after the first paint, and it needs extra permissions.
- **The app database** (`rusqlite`, §7.7): rejected for now; it does not exist yet. Preferences can move there when it does.

**Resizable panels** (maintainer)
- **`react-resizable-panels`** (chosen), the library that shadcn/ui's Resizable wraps. Its separators have ARIA roles and keyboard support.
- **Our own splitter**: rejected; more code for the same result.

**System theme on Linux** (maintainer)
- **Decide when the app is tested on Linux** (chosen), after CI exists (T1.7). In system mode the UI follows the webview's `prefers-color-scheme`. Tauri's `dbus` feature is off (ADR-0009), so on Linux that value may not follow the desktop setting. KI-5 stays open.

**`graceful-fs` 4.2.12, BlueOak-1.0.0** (maintainer)
- A file system helper inside `@tailwindcss/vite` (through `enhanced-resolve`), used only while building. **Chosen: a development-only exception** in `scripts/js-license-policy.json`, scoped to this package and license, like the T1.2 exceptions (ADR-0009). The check fails if it becomes a production dependency.

**Other choices** (agent)
- **Window state: `tauri-plugin-window-state` 2.5.1**, the latest 2.x release (3.0.0 is an alpha). §5 lists the plugin. It runs with its default flags (size, position, maximized, visible, decorations, fullscreen) and saves to `.window-state.json` in the app's config directory (`%APPDATA%/dev.noiladb.noila/` on Windows). The UI does not call the plugin, so it has no capability.
- **Layout:**
  - sidebar, workspace and AI panel are panels of one horizontal group; the status bar sits below;
  - panel widths are stored in percent, separately for the layout with the AI panel and the layout without it, so each keeps its own widths. The layout the user asked for (`requestedLayout`) is stored, not the one a small window forced;
  - a hidden AI panel is removed from the group, not collapsed to zero width;
  - the AI panel is open by default, so the whole §4.1 layout is visible. The status bar button and the panel's close button toggle it.
- **Theme:**
  - the `dark` class on `<html>` switches the CSS variables in `index.css`; system mode follows `prefers-color-scheme` and reacts when it changes;
  - the theme is applied in `main.tsx` before the first render;
  - inside Tauri, the native window theme follows the choice, so the title bar matches. That needs one permission, `core:window:allow-set-theme`, in `capabilities/main.json`. It is the only permission the webview has (§7.6, least privilege).
- **Own palette** (R1): neutral grays with a teal accent taken from the app icon, in OKLCH.
- **Native feel** (§4.1):
  - `tauri.conf.json` turns off WebView2's browser shortcuts (`browserAcceleratorKeys: false`) and zoom keys (`zoomHotkeysEnabled: false`, which is the default but is now explicit). Both apply only on Windows;
  - `src/native-feel.ts` blocks the same behaviors on every platform: reload, back and forward (keys and mouse buttons), print, find in page, view source, open, save, new window, zoom keys, Ctrl + wheel and pinch zoom, the default context menu, and file drops that would replace the page. It only calls `preventDefault`, so the app's own shortcuts still see each event;
  - text fields keep the webview's text menu (cut, copy, paste) and Alt + arrow word navigation until Noila has its own context menus;
  - in development builds, Shift + right-click opens the webview's menu with "Inspect". `browserAcceleratorKeys: false` also turns off F12 and Ctrl+Shift+I in development, so this is the way to the developer tools;
  - chrome text is not selectable (`index.css`); the app version in the status bar is.
- **Radix dropdown menus are not modal** (`modal={false}`). A modal menu locks scrolling by inserting a `<style>` element at run time, which the CSP (`style-src 'self'`) blocks.
- **i18n:** `i18next` with `react-i18next`. The English strings are a TypeScript object (`src/i18n/en.ts`), bundled, so initialization is synchronous. Keys are typed through `CustomTypeOptions`, so a wrong key fails the type check. Components never contain literal UI text.
- **App version:** read from `apps/desktop/package.json` by Vite at build time (`__APP_VERSION__`). Keeping that version equal to `Cargo.toml` and `tauri.conf.json` is part of the release pipeline (T1.8).
- **Relative imports**, no `@/` path alias: an alias needs matching settings in Vite, TypeScript and Vitest.
- **TanStack Query** (§5) is not added yet: there is no IPC data. It comes with the first command that returns data (Phase 2).

## Decision

As chosen above. Exact versions are in ADR-0001, "Pinned versions".

## Consequences

- Dev builds (`http://localhost:1420`) and release builds (`http://tauri.localhost`) have different origins, so they keep separate UI preferences. Both share the window state, which belongs to the app identifier.
- The webview has one Tauri permission. Every new permission needs a reason in an ADR (§7.6).
- Opening tabs and our own context menus and shortcuts come with the features that need them. §4.1 asks to persist open tabs; that starts when tabs exist.
- On Linux, system mode may not follow the desktop setting (KI-5).
- Developers reach the developer tools in dev builds with Shift + right-click, "Inspect".

## What was verified, and what was not

Verified on 2026-12-04 on the maintainer's Windows 11 machine (details in the T1.3 entry of `docs/PROGRESS.md`):
- `pnpm check` passes. Component tests cover the stored theme, system mode and its changes, the theme menu, the AI panel toggle and its persistence, restoring panel widths for both layouts, and saving resized widths. Native-feel handlers have unit tests.
- In `pnpm tauri dev`, through screenshots and mouse and keyboard input: the layout, the dark theme with a dark title bar, the system theme, dragging the sidebar width, hiding and showing the AI panel, no context menu on chrome, no reload on F5, Ctrl+R or Ctrl+Shift+R, and no zoom on Ctrl+= or Ctrl + wheel. After closing and reopening the app, the window position, theme, sidebar width and AI panel state were restored.
- The release build (`pnpm tauri build`, no installer) starts and renders the styled layout under the CSP.

Not verified:
- the theme menu and the native-feel rules in the release build (the agent's request to control the release window got no answer);
- in any build: Alt + Left and Right, the mouse's back and forward buttons, touchpad pinch zoom, dropping a file on the window, and Shift + right-click "Inspect" in dev builds.

These items are on the maintainer's visual check list in `docs/PROGRESS.md`. Also not verified:
- Linux and macOS;
- that the webview enforces the CSP (KI-4).
