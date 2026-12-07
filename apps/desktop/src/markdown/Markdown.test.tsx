import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { decodeEntities, isOpenableLink, Markdown } from "./Markdown";

function renderMarkdown(source: string) {
  const onOpenLink = vi.fn();
  const { container } = render(<Markdown source={source} onOpenLink={onOpenLink} />);
  return { container, onOpenLink };
}

describe("Markdown", () => {
  it("renders release notes as elements", () => {
    const { container } = renderMarkdown(
      [
        "### Added",
        "- In-app updates with **signed** packages",
        "- A `Check for updates` item, _in the help menu_",
        "",
        "### Fixed",
        "1. One",
        "2. Two",
        "",
        "> A quote",
        "",
        "```sql",
        "SELECT 1 < 2;",
        "```",
        "",
        "~~gone~~ and a line  ",
        "break",
      ].join("\n"),
    );

    expect(screen.getByRole("heading", { level: 5, name: "Added" })).toBeTruthy();
    expect(screen.getByRole("heading", { level: 5, name: "Fixed" })).toBeTruthy();
    const lists = container.querySelectorAll("ul, ol");
    expect(lists).toHaveLength(2);
    expect(lists[0]?.querySelectorAll("li")).toHaveLength(2);
    expect(container.querySelector("strong")?.textContent).toBe("signed");
    expect(container.querySelector("em")?.textContent).toBe("in the help menu");
    expect(container.querySelector("code")?.textContent).toBe("Check for updates");
    expect(container.querySelector("ol")?.getAttribute("start")).toBe("1");
    expect(container.querySelector("blockquote")?.textContent).toBe("A quote");
    expect(container.querySelector("pre code")?.textContent).toBe("SELECT 1 < 2;");
    expect(container.querySelector("del")?.textContent).toBe("gone");
    expect(container.querySelector("br")).not.toBeNull();
  });

  it("shows raw HTML as text and never creates it", () => {
    const { container } = renderMarkdown(
      [
        "<script>alert(1)</script>",
        "",
        'Text <img src="x" onerror="alert(1)"> and <b>bold</b> and <a href="https://example.com">a</a>.',
        "",
        '<iframe src="https://example.com"></iframe>',
        "",
        "<style>body { display: none }</style>",
      ].join("\n"),
    );

    expect(container.querySelector("script, img, b, a, iframe, style")).toBeNull();
    expect(container.textContent).toContain("<script>alert(1)</script>");
    expect(container.textContent).toContain('<img src="x" onerror="alert(1)">');
    expect(container.textContent).toContain("<b>bold</b>");
    expect(container.textContent).toContain("<style>body { display: none }</style>");
    // Nothing in the output carries an event handler or a source attribute.
    for (const element of container.querySelectorAll("*")) {
      for (const attribute of element.getAttributeNames()) {
        expect(attribute.startsWith("on")).toBe(false);
        expect(["src", "href", "srcset", "style"]).not.toContain(attribute);
      }
    }
  });

  it("opens https links through the callback, not through the webview", () => {
    const { container, onOpenLink } = renderMarkdown(
      "See [the release](https://github.com/noiladb/noila/releases/tag/v0.1.1) and <https://example.com/a>.",
    );

    expect(container.querySelector("a")).toBeNull();
    const link = screen.getByRole("button", { name: "the release" });
    expect(link.getAttribute("title")).toBe("https://github.com/noiladb/noila/releases/tag/v0.1.1");
    fireEvent.click(link);
    expect(onOpenLink).toHaveBeenCalledWith("https://github.com/noiladb/noila/releases/tag/v0.1.1");

    fireEvent.click(screen.getByRole("button", { name: "https://example.com/a" }));
    expect(onOpenLink).toHaveBeenLastCalledWith("https://example.com/a");
  });

  it("shows other links as plain text", () => {
    const { container, onOpenLink } = renderMarkdown(
      [
        "[plain http](http://example.com)",
        "[script](javascript:alert(1))",
        "[file](file:///C:/Windows/System32/cmd.exe)",
        "[mail](mailto:someone@example.com)",
        "[relative](../docs/README.md)",
        "[data](data:text/html,<script>alert(1)</script>)",
      ].join(" "),
    );

    expect(screen.queryByRole("button")).toBeNull();
    expect(container.querySelector("a")).toBeNull();
    for (const text of ["plain http", "script", "file", "mail", "relative", "data"]) {
      expect(container.textContent).toContain(text);
    }
    expect(onOpenLink).not.toHaveBeenCalled();
  });

  it("shows images as their alternative text and loads nothing", () => {
    const { container } = renderMarkdown(
      '![A screenshot of the dialog](https://example.com/x.png "Title")',
    );
    expect(container.querySelector("img")).toBeNull();
    expect(container.textContent).toBe("A screenshot of the dialog");
  });

  it("renders task lists with disabled checkboxes and tables", () => {
    const { container } = renderMarkdown(
      [
        "- [x] Done",
        "- [ ] Open",
        "",
        "| Platform | Package |",
        "|---|---|",
        "| Linux | .deb |",
      ].join("\n"),
    );

    const boxes = container.querySelectorAll<HTMLInputElement>("input[type=checkbox]");
    expect([...boxes].map((box) => [box.checked, box.disabled])).toEqual([
      [true, true],
      [false, true],
    ]);
    expect(screen.getByRole("columnheader", { name: "Platform" })).toBeTruthy();
    expect(screen.getByRole("cell", { name: ".deb" })).toBeTruthy();
  });

  it("decodes character references in text, but not in code", () => {
    const { container } = renderMarkdown("Fish &amp; chips &lt;3 &#65;&#x42; &copy; `&amp;`");
    expect(container.textContent).toBe("Fish & chips <3 AB &copy; &amp;");
  });
});

describe("decodeEntities", () => {
  it("decodes the common named and all numeric references", () => {
    expect(decodeEntities("&amp;&lt;&gt;&quot;&apos;&nbsp;")).toBe("&<>\"'\u00a0");
    expect(decodeEntities("&#128512; &#x1F600;")).toBe("\u{1F600} \u{1F600}");
  });

  it("replaces references to invalid code points", () => {
    expect(decodeEntities("&#0; &#xD800; &#1114112;")).toBe("\ufffd \ufffd \ufffd");
  });

  it("keeps unknown names and plain ampersands", () => {
    expect(decodeEntities("AT&T &unknown; & ;")).toBe("AT&T &unknown; & ;");
  });
});

describe("isOpenableLink", () => {
  it("accepts only https links", () => {
    expect(isOpenableLink("https://example.com")).toBe(true);
    expect(isOpenableLink("HTTPS://example.com")).toBe(true);
    for (const href of [
      "http://example.com",
      "javascript:alert(1)",
      "https://",
      " https://x",
      "/x",
      "",
    ]) {
      expect(isOpenableLink(href)).toBe(false);
    }
  });
});
