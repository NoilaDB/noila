import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { App } from "./App";

describe("App", () => {
  it("renders the shell with the theme applied", () => {
    render(<App />);
    expect(screen.getByRole("navigation", { name: "Connections" })).toBeTruthy();
    expect(screen.getByRole("contentinfo", { name: "Status bar" })).toBeTruthy();
    expect(document.documentElement.dataset.theme).toBe("light");
  });
});
