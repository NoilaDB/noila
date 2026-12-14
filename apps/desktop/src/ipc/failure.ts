// A failed command as the UI keeps it, and its message in the UI language.
import type { TFunction } from "i18next";
import { en } from "../i18n/en";
import { isCommandError } from "./command-error";

/** A command error (MASTER.md §7.6), or `UNKNOWN` for a rejection that is not one, such as a refused permission. */
export interface Failure {
  code: string;
  /** English, from Rust: shown under the translated message, because it often says more. */
  message: string;
  detail?: string;
  serverCode?: string;
}

export function failureOf(error: unknown): Failure {
  if (isCommandError(error)) {
    const failure: Failure = { code: error.code, message: error.message };
    if (error.detail !== undefined) {
      failure.detail = error.detail;
    }
    if (error.serverCode !== undefined) {
      failure.serverCode = error.serverCode;
    }
    return failure;
  }
  return { code: "UNKNOWN", message: error instanceof Error ? error.message : String(error) };
}

type ErrorCode = keyof typeof en.errors;

function isErrorCode(code: string): code is ErrorCode {
  return Object.hasOwn(en.errors, code);
}

/** The translated message for the failure's code, or its English message when the code has no translation. */
export function failureText(t: TFunction, failure: Failure): string {
  return isErrorCode(failure.code) ? t(`errors.${failure.code}`) : failure.message;
}
