// The SSH host key prompt (MASTER.md §7.9, T2.6b, ADR-0023). A connection test through a tunnel whose SSH server
// presents an unknown host key returns the key's fingerprint and a token instead of connecting; the UI shows the
// fingerprint and, if the user trusts it, Rust records the key and the test runs again. Only the token goes back to
// Rust, so the webview can trust only a key that a server presented. This module loads no IPC code, so that the test
// setup can reset it; the dialog is HostKeyDialog.tsx.

import { create } from "zustand";
import type { HostKeyPrompt } from "../ipc/bindings";

export type { HostKeyPrompt };

interface HostKeyRequest {
  prompt: HostKeyPrompt;
  resolve: (trusted: boolean) => void;
}

export interface HostKeyState {
  /** The open prompt, or `null`. */
  request: HostKeyRequest | null;
}

export const INITIAL_HOST_KEY_STATE: HostKeyState = { request: null };

export const useHostKeyStore = create<HostKeyState>()(() => INITIAL_HOST_KEY_STATE);

/** Opens the prompt. Resolves to whether the user trusted the key and Rust recorded it. */
export function requestHostKeyDecision(prompt: HostKeyPrompt): Promise<boolean> {
  useHostKeyStore.getState().request?.resolve(false);
  return new Promise((resolve) => {
    useHostKeyStore.setState({ request: { prompt, resolve } });
  });
}

/** Closes the prompt. */
export function finishHostKeyRequest(trusted: boolean): void {
  const { request } = useHostKeyStore.getState();
  useHostKeyStore.setState({ request: null });
  request?.resolve(trusted);
}
