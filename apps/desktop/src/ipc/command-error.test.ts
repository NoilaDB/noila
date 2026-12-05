import { describe, expect, it } from "vitest";
import { isCommandError } from "./command-error";

describe("isCommandError", () => {
  it("accepts the command error shape, with or without detail", () => {
    expect(isCommandError({ code: "LOG_FOLDER_OPEN_FAILED", message: "Failed." })).toBe(true);
    expect(isCommandError({ code: "X", message: "Failed.", detail: "why" })).toBe(true);
  });

  it("refuses other values", () => {
    for (const value of [
      null,
      undefined,
      "a bare string",
      42,
      { code: "X" },
      { message: "Failed." },
      { code: 1, message: "Failed." },
      { code: "X", message: "Failed.", detail: 7 },
    ]) {
      expect(isCommandError(value)).toBe(false);
    }
  });
});
