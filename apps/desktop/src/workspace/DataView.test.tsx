import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { StrictMode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", async () => ({
  invoke,
  Channel: (await import("../test/channel")).FakeChannel,
}));

import { useConnectionsStore } from "../connections/connection-store";
import { finishHostKeyRequest, useHostKeyStore } from "../connections/host-key-store";
import { LOCAL } from "../connections/test-data";
import type { Cell } from "../ipc/bindings";
import { resultEvents, streams } from "../test/channel";
import { fakeDataEditor } from "../test/fake-data-editor";
import { argsOf, commandError, commandsCalled, type Handler, respond } from "../test/ipc";
import { DataView } from "./DataView";
import type { TabTarget } from "./tabs-store";

const TEXTS: TabTarget = {
  connectionId: LOCAL.id,
  database: "noila_fixture",
  kind: "table",
  name: "texts",
};
const SERVER = { server: "MySQL", version: "8.4.3", sessionTimeZone: "+05:00" };
const COLUMNS = [
  { name: "id", typeName: "INT" },
  { name: "body", typeName: "TEXT" },
];

function rows(from: number, count: number): Cell[][] {
  return Array.from({ length: count }, (_, index) => [from + index, `row ${String(from + index)}`]);
}

/** A table of `total` rows, of which browse_table sends the page that its request asks for. */
function table(total: number): Handler {
  return streams((args) => {
    const { pageSize, offset } = args.request as { pageSize: number; offset: number };
    const count = Math.max(0, Math.min(pageSize, total - offset));
    return resultEvents(COLUMNS, rows(offset + 1, count), offset + count < total);
  });
}

const FIRST_REQUEST = {
  filters: [],
  matchAny: false,
  condition: null,
  order: [],
  pageSize: 1_000,
  offset: 0,
};

function requests(): unknown[] {
  return argsOf(invoke, "browse_table").map((args) => args.request);
}

function handlers(overrides: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    open_tab_session: () => ({ kind: "opened", sessionId: "tab-1", server: SERVER }),
    close_tab_session: () => null,
    reconnect_tab_session: ({ sessionId }) => ({ kind: "opened", sessionId, server: SERVER }),
    acknowledge_rows: () => null,
    browse_table: table(3),
    ...overrides,
  };
}

function shownRows(): string[][] {
  return within(screen.getByRole("grid"))
    .getAllByRole("row")
    .slice(1)
    .map((row) =>
      within(row)
        .getAllByRole("gridcell")
        .map((cell) => cell.textContent),
    );
}

async function click(name: string) {
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name }));
    await Promise.resolve();
  });
}

describe("the data tab", () => {
  beforeEach(() => {
    invoke.mockReset();
    useConnectionsStore.setState({ status: { kind: "ready" }, connections: [LOCAL] });
  });

  it("opens a session of its own, shows the table's rows, and closes the session with the tab", async () => {
    respond(invoke, handlers());
    const { unmount } = render(<DataView target={TEXTS} />);

    expect(screen.getByRole("status").textContent).toBe("Loading…");
    expect(await screen.findByRole("region", { name: "The rows of texts" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "texts" })).toBeTruthy();
    expect(screen.getByText("Table · noila_fixture · Local")).toBeTruthy();
    expect(shownRows()).toEqual([
      ["1", "row 1"],
      ["2", "row 2"],
      ["3", "row 3"],
    ]);
    expect(screen.getByRole("status").textContent).toBe("3 rows");
    expect(screen.getByText("Session time zone: +05:00")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Next page" }).hasAttribute("disabled")).toBe(true);
    expect(screen.getByRole("button", { name: "Previous page" }).hasAttribute("disabled")).toBe(
      true,
    );
    expect(argsOf(invoke, "open_tab_session")).toEqual([{ connectionId: LOCAL.id }]);
    expect(argsOf(invoke, "browse_table")).toEqual([
      expect.objectContaining({
        sessionId: "tab-1",
        database: "noila_fixture",
        name: "texts",
        request: FIRST_REQUEST,
      }),
    ]);

    unmount();
    expect(argsOf(invoke, "close_tab_session")).toEqual([{ sessionId: "tab-1" }]);
  });

  it("pages through the table, and runs the page's SELECT again on Refresh", async () => {
    respond(invoke, handlers({ browse_table: table(2_500) }));
    render(<DataView target={TEXTS} />);

    expect(await screen.findByText("Rows 1–1,000")).toBeTruthy();
    await click("Next page");
    expect(await screen.findByText("Rows 1,001–2,000")).toBeTruthy();
    expect(shownRows()[0]).toEqual(["1001", "row 1001"]);
    await click("Next page");
    expect(await screen.findByText("Rows 2,001–2,500")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Next page" }).hasAttribute("disabled")).toBe(true);
    await click("Previous page");
    expect(await screen.findByText("Rows 1,001–2,000")).toBeTruthy();
    await click("Refresh");
    expect(await screen.findByText("Rows 1,001–2,000")).toBeTruthy();
    await click("First page");
    expect(await screen.findByText("Rows 1–1,000")).toBeTruthy();
    await act(async () => {
      fireEvent.change(screen.getByRole("combobox", { name: "Rows per page" }), {
        target: { value: "500" },
      });
      await Promise.resolve();
    });
    expect(await screen.findByText("Rows 1–500")).toBeTruthy();

    const pages = argsOf(invoke, "browse_table").map((args) => {
      const { pageSize, offset } = args.request as { pageSize: number; offset: number };
      return [pageSize, offset];
    });
    expect(pages).toEqual([
      [1_000, 0],
      [1_000, 1_000],
      [1_000, 2_000],
      [1_000, 1_000],
      [1_000, 1_000],
      [1_000, 0],
      [500, 0],
    ]);
    // The session stays open between the runs.
    expect(argsOf(invoke, "open_tab_session")).toHaveLength(1);
  });

  it("sorts by a column when its header is clicked, then the other way, then not, from the first page", async () => {
    respond(invoke, handlers({ browse_table: table(2_500) }));
    render(<DataView target={TEXTS} />);
    await screen.findByText("Rows 1–1,000");
    await click("Next page");
    await screen.findByText("Rows 1,001–2,000");

    const clickHeader = async (index: number) => {
      await act(async () => {
        fakeDataEditor.props?.onHeaderClicked?.(index, {} as never);
        await Promise.resolve();
      });
    };
    await clickHeader(0);
    expect(await screen.findByText("Sorted by id, ascending")).toBeTruthy();
    expect(screen.getByText("Rows 1–1,000")).toBeTruthy();
    expect(screen.getByRole("columnheader", { name: "id, sorted ascending" })).toBeTruthy();
    await clickHeader(0);
    expect(await screen.findByText("Sorted by id, descending")).toBeTruthy();
    expect(screen.getByRole("columnheader", { name: "id, sorted descending" })).toBeTruthy();
    await clickHeader(1);
    expect(await screen.findByText("Sorted by body, ascending")).toBeTruthy();
    await clickHeader(1);
    await clickHeader(1);
    await waitFor(() => {
      expect(screen.queryByText(/Sorted by/)).toBeNull();
    });
    expect(screen.getByRole("columnheader", { name: "body" })).toBeTruthy();

    expect(requests().slice(2)).toEqual([
      { ...FIRST_REQUEST, order: [{ column: "id", descending: false }] },
      { ...FIRST_REQUEST, order: [{ column: "id", descending: true }] },
      { ...FIRST_REQUEST, order: [{ column: "body", descending: false }] },
      { ...FIRST_REQUEST, order: [{ column: "body", descending: true }] },
      FIRST_REQUEST,
    ]);
  });

  it("filters with the builder and a condition, checks each value first, and clears them", async () => {
    respond(invoke, handlers({ browse_table: table(2_500) }));
    render(<DataView target={TEXTS} />);
    await screen.findByText("Rows 1–1,000");
    await click("Next page");
    await screen.findByText("Rows 1,001–2,000");

    await click("Filter");
    const panel = screen.getByRole("form", { name: "Filters and sort" });
    const inPanel = within(panel);
    expect(screen.getByRole("button", { name: "Filter" }).getAttribute("aria-expanded")).toBe(
      "true",
    );
    const change = async (label: string, value: string) => {
      await act(async () => {
        fireEvent.change(inPanel.getByLabelText(label), { target: { value } });
        await Promise.resolve();
      });
    };
    await click("Add filter");
    // A number column offers comparisons and NULL checks, not text patterns.
    expect(
      within(inPanel.getByLabelText("Comparison of filter 1"))
        .getAllByRole("option")
        .map((option) => option.textContent),
    ).toEqual([
      "equals",
      "does not equal",
      "is less than",
      "is at most",
      "is greater than",
      "is at least",
      "is NULL",
      "is not NULL",
    ]);
    await change("Comparison of filter 1", "greater");
    await change("Value of filter 1", "1 OR 1=1");
    await click("Add filter");
    await change("Column of filter 2", "body");
    await change("Comparison of filter 2", "contains");
    await change("Value of filter 2", "50%");
    await change("Rows match", "any");
    await change("SQL condition", "  id < 8  ");
    await change("Sort by", "body");
    await change("Order", "descending");

    await click("Apply");
    expect(inPanel.getByText("Enter a number, such as -12.5 or 1e6.")).toBeTruthy();
    expect(inPanel.getByLabelText("Value of filter 1").getAttribute("aria-invalid")).toBe("true");
    expect(requests()).toHaveLength(2);

    await change("Value of filter 1", " 2 ");
    await click("Apply");
    expect(await screen.findByRole("button", { name: "Filter (3)" })).toBeTruthy();
    expect(requests().at(-1)).toEqual({
      filters: [
        { column: "id", operator: "greater", value: { kind: "number", text: "2" } },
        { column: "body", operator: "contains", value: { kind: "text", text: "50%" } },
      ],
      matchAny: true,
      condition: "id < 8",
      order: [{ column: "body", descending: true }],
      pageSize: 1_000,
      offset: 0,
    });

    await click("Remove filter 2");
    await change("Comparison of filter 1", "isNull");
    expect(inPanel.queryByLabelText("Value of filter 1")).toBeNull();
    await click("Apply");
    await waitFor(() => {
      expect(requests().at(-1)).toMatchObject({
        filters: [{ column: "id", operator: "isNull", value: null }],
      });
    });

    await click("Clear all");
    await waitFor(() => {
      expect(requests().at(-1)).toEqual(FIRST_REQUEST);
    });
    expect(screen.getByRole("button", { name: "Filter" })).toBeTruthy();
  });

  it("shows why Rust refused the condition, with Rust's own message", async () => {
    respond(
      invoke,
      handlers({
        browse_table: (args) => {
          const { condition } = args.request as { condition: string | null };
          if (condition !== null) {
            throw commandError(
              "CONDITION_INVALID",
              "The condition holds a semicolon. It is one condition, not a statement. (at character 6)",
            );
          }
          return table(3)(args);
        },
      }),
    );
    render(<DataView target={TEXTS} />);
    await screen.findByText("3 rows");
    await click("Filter");
    await act(async () => {
      fireEvent.change(screen.getByLabelText("SQL condition"), {
        target: { value: "id = 1; DROP TABLE texts" },
      });
      await Promise.resolve();
    });
    await click("Apply");
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("The SQL condition cannot be used.");
    expect(alert.textContent).toContain("(at character 6)");
    // The panel keeps the condition, to be corrected.
    expect(screen.getByLabelText<HTMLInputElement>("SQL condition").value).toBe(
      "id = 1; DROP TABLE texts",
    );
  });

  it("keeps showing the rows while Refresh loads them again, so that the column widths stay", async () => {
    let answer: () => void = () => undefined;
    let calls = 0;
    respond(
      invoke,
      handlers({
        browse_table: (args) => {
          calls += 1;
          if (calls === 1) {
            return table(3)(args);
          }
          return new Promise((resolve) => {
            answer = () => {
              resolve(table(3)(args));
            };
          });
        },
      }),
    );
    render(<DataView target={TEXTS} />);
    await screen.findByText("3 rows");
    const widths = () =>
      (fakeDataEditor.props?.columns ?? []).map((column) => ("width" in column ? column.width : 0));
    act(() => {
      fakeDataEditor.props?.onColumnResize?.(fakeDataEditor.props.columns[1] as never, 333, 1, 333);
    });
    expect(widths()[1]).toBe(333);

    await click("Refresh");
    expect(screen.getByRole("status").textContent).toBe("Loading…");
    expect(shownRows()).toHaveLength(3);
    expect(screen.getByRole("button", { name: "Next page" }).hasAttribute("disabled")).toBe(true);
    await act(async () => {
      answer();
      await Promise.resolve();
    });
    expect(await screen.findByText("3 rows")).toBeTruthy();
    expect(widths()[1]).toBe(333);
  });

  it("shows a failure, and tries again on request", async () => {
    let calls = 0;
    respond(
      invoke,
      handlers({
        browse_table: (args) => {
          calls += 1;
          if (calls === 1) {
            throw commandError("DB_SERVER_ERROR", "Table 'noila_fixture.texts' doesn't exist", {
              serverCode: "1146",
            });
          }
          return table(3)(args);
        },
      }),
    );
    render(<DataView target={TEXTS} />);

    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Table 'noila_fixture.texts' doesn't exist");
    expect(alert.textContent).toContain("1146");
    await click("Try again");
    expect(await screen.findByText("3 rows")).toBeTruthy();
  });

  it("shows a failed page's error, and tries the page again on request", async () => {
    let calls = 0;
    respond(
      invoke,
      handlers({
        browse_table: (args) => {
          calls += 1;
          if (calls === 2) {
            return streams([
              { kind: "started", executionId: "execution-2" },
              {
                kind: "failed",
                error: { code: "DB_TIMEOUT", message: "The server did not answer in time." },
              },
            ])(args);
          }
          return table(1_500)(args);
        },
      }),
    );
    render(<DataView target={TEXTS} />);

    await screen.findByText("Rows 1–1,000");
    await click("Next page");
    expect((await screen.findByRole("alert")).textContent).toContain(
      "The server did not answer in time.",
    );
    await click("Try again");
    expect(await screen.findByText("Rows 1,001–1,500")).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("opens a new session once when Rust closed the tab's session with its connection", async () => {
    let calls = 0;
    let sessions = 0;
    respond(
      invoke,
      handlers({
        open_tab_session: () => {
          sessions += 1;
          return { kind: "opened", sessionId: `tab-${String(sessions)}`, server: SERVER };
        },
        browse_table: (args) => {
          calls += 1;
          if (calls === 2) {
            throw commandError("SESSION_NOT_OPEN", "The session is not open.");
          }
          return table(3)(args);
        },
      }),
    );
    render(<DataView target={TEXTS} />);
    await screen.findByText("3 rows");

    await click("Refresh");
    await screen.findByText("3 rows");
    expect(argsOf(invoke, "browse_table").map((args) => args.sessionId)).toEqual([
      "tab-1",
      "tab-1",
      "tab-2",
    ]);
  });

  it("offers to reconnect a lost session, and runs nothing again by itself", async () => {
    let lost = true;
    respond(
      invoke,
      handlers({
        browse_table: (args) => {
          if (lost) {
            throw commandError("CONNECTION_LOST", "The connection to the server was lost.");
          }
          return table(3)(args);
        },
      }),
    );
    render(<DataView target={TEXTS} />);

    await screen.findByRole("alert");
    expect(argsOf(invoke, "browse_table")).toHaveLength(1);
    expect(commandsCalled(invoke)).not.toContain("reconnect_tab_session");

    lost = false;
    await click("Reconnect");
    expect(await screen.findByText("3 rows")).toBeTruthy();
    expect(argsOf(invoke, "reconnect_tab_session")).toEqual([{ sessionId: "tab-1" }]);
    expect(argsOf(invoke, "browse_table")).toHaveLength(2);
  });

  it("reconnects and loads the page again when the session was lost on the way to it", async () => {
    let calls = 0;
    respond(
      invoke,
      handlers({
        browse_table: (args) => {
          calls += 1;
          if (calls === 2) {
            throw commandError("CONNECTION_LOST", "The connection to the server was lost.");
          }
          return table(1_500)(args);
        },
      }),
    );
    render(<DataView target={TEXTS} />);
    await screen.findByText("Rows 1–1,000");

    await click("Next page");
    await screen.findByRole("alert");
    await click("Reconnect");
    expect(await screen.findByText("Rows 1,001–1,500")).toBeTruthy();
    expect(argsOf(invoke, "reconnect_tab_session")).toEqual([{ sessionId: "tab-1" }]);
  });

  it("asks about an unknown SSH host key, and opens nothing if it is not trusted", async () => {
    const prompt = {
      host: "bastion.example.test",
      port: 22,
      algorithm: "ssh-ed25519",
      fingerprint: "SHA256:abc",
      token: "token-1",
    };
    respond(invoke, handlers({ open_tab_session: () => ({ kind: "unknownHostKey", prompt }) }));
    render(<DataView target={TEXTS} />);

    await waitFor(() => {
      expect(useHostKeyStore.getState().request?.prompt).toEqual(prompt);
    });
    act(() => {
      finishHostKeyRequest(false);
    });
    expect((await screen.findByRole("alert")).textContent).toContain(
      "The SSH server's host key is not known.",
    );
    expect(commandsCalled(invoke)).not.toContain("browse_table");
  });

  it("opens one session and runs the SELECT once under StrictMode, and closes the session", async () => {
    respond(invoke, handlers());
    const { unmount } = render(
      <StrictMode>
        <DataView target={TEXTS} />
      </StrictMode>,
    );
    await screen.findByText("3 rows");
    expect(argsOf(invoke, "open_tab_session")).toHaveLength(1);
    expect(argsOf(invoke, "browse_table")).toHaveLength(1);
    expect(commandsCalled(invoke)).not.toContain("close_tab_session");

    unmount();
    expect(argsOf(invoke, "close_tab_session")).toEqual([{ sessionId: "tab-1" }]);
  });

  it("closes a session that opens after its tab was closed", async () => {
    let open: (value: unknown) => void = () => undefined;
    respond(
      invoke,
      handlers({
        open_tab_session: () =>
          new Promise((resolve) => {
            open = resolve;
          }),
      }),
    );
    const { unmount } = render(<DataView target={TEXTS} />);
    await waitFor(() => {
      expect(argsOf(invoke, "open_tab_session")).toHaveLength(1);
    });
    unmount();
    await act(async () => {
      open({ kind: "opened", sessionId: "tab-7", server: SERVER });
      await Promise.resolve();
    });
    await waitFor(() => {
      expect(argsOf(invoke, "close_tab_session")).toEqual([{ sessionId: "tab-7" }]);
    });
    expect(commandsCalled(invoke)).not.toContain("browse_table");
  });
});
