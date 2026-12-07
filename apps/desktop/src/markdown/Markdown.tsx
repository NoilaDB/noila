// Markdown from untrusted sources, such as release notes and later AI output, rendered as React elements
// (MASTER.md §7.6, ADR-0015). `marked` only splits the text into tokens; this file turns each token into an
// element and never produces HTML from the input:
// - raw HTML in the text is shown as the text it is;
// - images are shown as their alternative text, so nothing is loaded from the network;
// - an https link is a button that asks the Rust side to open it in the system browser; other links are text.
import { Lexer, type MarkedToken, type Token, type Tokens } from "marked";
import { type ReactNode, useMemo } from "react";
import { cn } from "../lib/utils";

interface Context {
  onOpenLink: (href: string) => void;
}

const NAMED_ENTITIES: Readonly<Record<string, string>> = {
  amp: "&",
  lt: "<",
  gt: ">",
  quot: '"',
  apos: "'",
  nbsp: " ",
};

/**
 * Decodes the character references that Markdown text may contain: the common named ones and every numeric one.
 * Other named references stay as written.
 */
export function decodeEntities(text: string): string {
  return text.replace(/&(#\d{1,7}|#[xX][\da-fA-F]{1,6}|[a-zA-Z]+);/g, (whole, name: string) => {
    if (name.startsWith("#")) {
      const hex = name[1] === "x" || name[1] === "X";
      const code = Number.parseInt(name.slice(hex ? 2 : 1), hex ? 16 : 10);
      return code > 0 && code <= 0x10ffff && (code < 0xd800 || code > 0xdfff)
        ? String.fromCodePoint(code)
        : "�";
    }
    return NAMED_ENTITIES[name] ?? whole;
  });
}

/** Whether `href` is a link that the system browser may open: https only, as the Rust side checks again. */
export function isOpenableLink(href: string): boolean {
  return /^https:\/\/[^\s]/i.test(href);
}

function children(tokens: Token[] | undefined, context: Context): ReactNode[] {
  return (tokens ?? []).map((token, index) => renderToken(token, index, context));
}

function renderList(token: Tokens.List, key: number, context: Context): ReactNode {
  const items = token.items.map((item, index) => (
    <li key={index}>{children(item.tokens, context)}</li>
  ));
  if (token.ordered) {
    const start = typeof token.start === "number" ? token.start : undefined;
    return (
      <ol key={key} start={start} className="list-decimal space-y-0.5 pl-5">
        {items}
      </ol>
    );
  }
  return (
    <ul key={key} className="list-disc space-y-0.5 pl-5">
      {items}
    </ul>
  );
}

function renderTable(token: Tokens.Table, key: number, context: Context): ReactNode {
  return (
    <table key={key} className="border-collapse text-left">
      <thead>
        <tr>
          {token.header.map((cell, index) => (
            <th key={index} className="border px-2 py-1 font-semibold">
              {children(cell.tokens, context)}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {token.rows.map((row, rowIndex) => (
          <tr key={rowIndex}>
            {row.map((cell, index) => (
              <td key={index} className="border px-2 py-1">
                {children(cell.tokens, context)}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function renderLink(token: Tokens.Link, key: number, context: Context): ReactNode {
  const content = children(token.tokens, context);
  if (!isOpenableLink(token.href)) {
    return <span key={key}>{content}</span>;
  }
  return (
    <button
      key={key}
      type="button"
      title={token.href}
      className="cursor-pointer text-primary underline underline-offset-2 hover:no-underline"
      onClick={() => {
        context.onOpenLink(token.href);
      }}
    >
      {content}
    </button>
  );
}

function renderToken(token: Token, key: number, context: Context): ReactNode {
  const known = token as MarkedToken;
  switch (known.type) {
    case "space":
    case "def":
      return null;
    case "heading": {
      // The dialog title is the page heading; the notes' own headings come below it.
      const Heading = `h${String(Math.min(known.depth + 2, 6))}` as "h3" | "h4" | "h5" | "h6";
      return (
        <Heading key={key} className="font-semibold">
          {children(known.tokens, context)}
        </Heading>
      );
    }
    case "paragraph":
      return <p key={key}>{children(known.tokens, context)}</p>;
    case "text":
      return known.tokens === undefined ? (
        decodeEntities(known.text)
      ) : (
        <span key={key}>{children(known.tokens, context)}</span>
      );
    case "list":
      return renderList(known, key, context);
    case "list_item":
      return <li key={key}>{children(known.tokens, context)}</li>;
    case "checkbox":
      return (
        <input
          key={key}
          type="checkbox"
          checked={known.checked}
          disabled
          readOnly
          className="mr-1.5 align-middle"
        />
      );
    case "blockquote":
      return (
        <blockquote key={key} className="space-y-2 border-l-2 pl-3 text-muted-foreground">
          {children(known.tokens, context)}
        </blockquote>
      );
    case "code":
      return (
        <pre key={key} className="overflow-x-auto rounded-md bg-muted p-2 font-mono text-xs">
          <code>{known.text}</code>
        </pre>
      );
    case "codespan":
      return (
        <code key={key} className="rounded bg-muted px-1 font-mono text-[0.9em]">
          {known.text}
        </code>
      );
    case "hr":
      return <hr key={key} />;
    case "table":
      return renderTable(known, key, context);
    case "strong":
      return <strong key={key}>{children(known.tokens, context)}</strong>;
    case "em":
      return <em key={key}>{children(known.tokens, context)}</em>;
    case "del":
      return <del key={key}>{children(known.tokens, context)}</del>;
    case "br":
      return <br key={key} />;
    case "escape":
      return known.text;
    case "link":
      return renderLink(known, key, context);
    case "image":
      return known.text === "" ? null : <span key={key}>{decodeEntities(known.text)}</span>;
    case "html":
      // Never rendered as HTML (MASTER.md §7.6): shown as the text it is.
      return known.text;
    default: {
      // A token type that a later marked version adds: its text, if it has any.
      const generic = token as Tokens.Generic;
      if (Array.isArray(generic.tokens)) {
        return <span key={key}>{children(generic.tokens, context)}</span>;
      }
      return typeof generic.text === "string" ? generic.text : null;
    }
  }
}

export interface MarkdownProps {
  /** The Markdown text. */
  source: string;
  /** Opens an https link from the text in the system browser. */
  onOpenLink: (href: string) => void;
  className?: string;
}

/** Markdown text as React elements, without raw HTML. */
export function Markdown({ source, onOpenLink, className }: MarkdownProps) {
  const tokens = useMemo(() => Lexer.lex(source, { gfm: true }), [source]);
  return (
    <div className={cn("space-y-2 text-sm leading-relaxed", className)}>
      {children(tokens, { onOpenLink })}
    </div>
  );
}
