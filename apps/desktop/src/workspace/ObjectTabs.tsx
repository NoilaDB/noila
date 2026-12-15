import { CheckIcon, CopyIcon, RefreshCwIcon } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import { useConnectionsStore } from "../connections/connection-store";
import {
  type ColumnItem_Serialize,
  commands,
  type ForeignKeyItem,
  type IndexItem_Serialize,
  type IndexPartItem_Serialize,
  type TableStructure_Serialize,
} from "../ipc/bindings";

// What Rust sends: the serialize side of the generated types, where no field is optional.
type ColumnItem = ColumnItem_Serialize;
type IndexItem = IndexItem_Serialize;
type IndexPartItem = IndexPartItem_Serialize;
type TableStructure = TableStructure_Serialize;
import { FailureMessage } from "../ipc/FailureMessage";
import { type Failure, failureOf } from "../ipc/failure";
import { reconnectConnection, withOpen } from "../tree/tree-actions";
import type { Tab, TabTarget } from "./tabs-store";

type Load<T> =
  { kind: "loading" } | { kind: "ready"; value: T } | { kind: "failed"; failure: Failure };

/** Loads a tab's content with `loader` when it is first shown, and again on `reload`. */
function useLoad<T>(
  loader: (target: TabTarget) => Promise<T>,
  target: TabTarget,
): { load: Load<T>; reload: () => void } {
  const [load, setLoad] = useState<Load<T>>({ kind: "loading" });
  const [round, setRound] = useState(0);
  useEffect(() => {
    let current = true;
    loader(target).then(
      (value) => {
        if (current) {
          setLoad({ kind: "ready", value });
        }
      },
      (error: unknown) => {
        if (current) {
          setLoad({ kind: "failed", failure: failureOf(error) });
        }
      },
    );
    return () => {
      current = false;
    };
  }, [loader, target, round]);
  const reload = useCallback(() => {
    setLoad({ kind: "loading" });
    setRound((value) => value + 1);
  }, []);
  return { load, reload };
}

function loadStructure(target: TabTarget): Promise<TableStructure> {
  return withOpen(target.connectionId, () =>
    commands.describeTable(target.connectionId, target.database, target.name),
  );
}

function loadDdl(target: TabTarget): Promise<string> {
  return withOpen(target.connectionId, () =>
    commands.getDdl(target.connectionId, target.database, target.kind, target.name),
  );
}

/** The tab's heading: the object, its kind, database and connection, and the tab's buttons. */
function Heading({ target, children }: { target: TabTarget; children: ReactNode }) {
  const { t } = useTranslation();
  const connection = useConnectionsStore((state) =>
    state.connections.find((saved) => saved.id === target.connectionId),
  );
  return (
    <header className="flex shrink-0 items-center gap-2 border-b px-3 py-2">
      <div className="min-w-0 flex-1">
        <h2 className="truncate text-sm font-semibold select-text">{target.name}</h2>
        <p className="truncate text-xs text-muted-foreground">
          {t(`tree.kind.${target.kind}`)} · {target.database}
          {connection === undefined ? null : ` · ${connection.settings.name}`}
        </p>
      </div>
      {children}
    </header>
  );
}

function RefreshButton({ onClick }: { onClick: () => void }) {
  const { t } = useTranslation();
  return (
    <Button variant="outline" size="xs" onClick={onClick}>
      <RefreshCwIcon aria-hidden="true" />
      {t("tree.menu.refresh")}
    </Button>
  );
}

function Loading() {
  const { t } = useTranslation();
  return (
    <p role="status" className="p-3 text-xs text-muted-foreground">
      {t("tree.status.loading")}
    </p>
  );
}

/** A failed load, with a button that tries again. If the connection was lost, the button reconnects it first: only
 * this click does, and nothing else runs again (MASTER.md §7.2, ADR-0026). */
function Failed({
  failure,
  connectionId,
  onRetry,
}: {
  failure: Failure;
  connectionId: string;
  onRetry: () => void;
}) {
  const { t } = useTranslation();
  const lost = failure.code === "CONNECTION_LOST";
  return (
    <div className="flex flex-col gap-2 p-3 text-sm">
      <FailureMessage failure={failure} />
      <Button
        variant="outline"
        size="xs"
        className="self-start"
        onClick={() => {
          if (lost) {
            void reconnectConnection(connectionId).then((reconnected) => {
              if (reconnected) {
                onRetry();
              }
            });
          } else {
            onRetry();
          }
        }}
      >
        {lost ? t("tree.menu.reconnect") : t("common.tryAgain")}
      </Button>
    </div>
  );
}

/** A column's default as the structure shows it: `NULL`, the value, or the expression. */
function DefaultCell({ column }: { column: ColumnItem }) {
  const { t } = useTranslation();
  const value = column.default;
  if (value === null) {
    return null;
  }
  switch (value.kind) {
    case "null":
      return <span className="text-muted-foreground italic">NULL</span>;
    case "value":
      return <span>{value.text}</span>;
    case "expression":
      return (
        <span>
          {value.sql} <span className="text-muted-foreground">({t("structure.expression")})</span>
        </span>
      );
  }
}

function partText(part: IndexPartItem): string {
  const order = part.descending ? " DESC" : "";
  if (part.kind === "expression") {
    return `(${part.sql})${order}`;
  }
  return `${part.name}${part.prefixLength === null ? "" : `(${String(part.prefixLength)})`}${order}`;
}

function Section({
  title,
  empty,
  children,
}: {
  title: string;
  empty: boolean;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <section aria-label={title} className="flex flex-col gap-1">
      <h3 className="text-xs font-semibold tracking-wide text-muted-foreground uppercase">
        {title}
      </h3>
      {empty ? <p className="text-sm text-muted-foreground">{t("structure.none")}</p> : children}
    </section>
  );
}

const TABLE_CLASS = "w-full border-collapse text-left text-sm select-text";
const HEAD_CLASS = "border-b px-2 py-1 text-xs font-medium text-muted-foreground";
const CELL_CLASS = "border-b px-2 py-1 align-top";

function Columns({ columns }: { columns: ColumnItem[] }) {
  const { t } = useTranslation();
  return (
    <table className={TABLE_CLASS}>
      <thead>
        <tr>
          <th className={HEAD_CLASS}>{t("structure.name")}</th>
          <th className={HEAD_CLASS}>{t("structure.type")}</th>
          <th className={HEAD_CLASS}>{t("structure.nullable")}</th>
          <th className={HEAD_CLASS}>{t("structure.default")}</th>
          <th className={HEAD_CLASS}>{t("structure.extra")}</th>
        </tr>
      </thead>
      <tbody>
        {columns.map((column) => (
          <tr key={column.name}>
            <td className={`${CELL_CLASS} font-medium`}>{column.name}</td>
            <td className={`${CELL_CLASS} font-mono text-xs`}>{column.dataType}</td>
            <td className={CELL_CLASS}>
              {column.nullable ? t("structure.yes") : t("structure.no")}
            </td>
            <td className={`${CELL_CLASS} font-mono text-xs`}>
              <DefaultCell column={column} />
            </td>
            <td className={CELL_CLASS}>
              {[
                column.autoIncrement ? t("structure.autoIncrement") : null,
                column.generated ? t("structure.generated") : null,
              ]
                .filter((mark) => mark !== null)
                .join(", ")}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Indexes({ indexes }: { indexes: IndexItem[] }) {
  const { t } = useTranslation();
  return (
    <table className={TABLE_CLASS}>
      <thead>
        <tr>
          <th className={HEAD_CLASS}>{t("structure.name")}</th>
          <th className={HEAD_CLASS}>{t("structure.columns")}</th>
          <th className={HEAD_CLASS}>{t("structure.indexKind")}</th>
        </tr>
      </thead>
      <tbody>
        {indexes.map((index) => (
          <tr key={index.name}>
            <td className={`${CELL_CLASS} font-medium`}>{index.name}</td>
            <td className={`${CELL_CLASS} font-mono text-xs`}>
              {index.parts.map(partText).join(", ")}
            </td>
            <td className={CELL_CLASS}>
              {index.primary
                ? t("structure.primary")
                : index.unique
                  ? t("structure.unique")
                  : t("structure.index")}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function ForeignKeys({ foreignKeys }: { foreignKeys: ForeignKeyItem[] }) {
  const { t } = useTranslation();
  return (
    <table className={TABLE_CLASS}>
      <thead>
        <tr>
          <th className={HEAD_CLASS}>{t("structure.name")}</th>
          <th className={HEAD_CLASS}>{t("structure.columns")}</th>
          <th className={HEAD_CLASS}>{t("structure.references")}</th>
        </tr>
      </thead>
      <tbody>
        {foreignKeys.map((foreignKey) => (
          <tr key={foreignKey.name}>
            <td className={`${CELL_CLASS} font-medium`}>{foreignKey.name}</td>
            <td className={`${CELL_CLASS} font-mono text-xs`}>{foreignKey.columns.join(", ")}</td>
            <td className={`${CELL_CLASS} font-mono text-xs`}>
              {`${foreignKey.referencedDatabase}.${foreignKey.referencedTable} (${foreignKey.referencedColumns.join(", ")})`}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** The structure of a table or view: its columns, indexes and foreign keys (T2.8). The data grid joins it in v0.3. */
export function StructureView({ target }: { target: TabTarget }) {
  const { t } = useTranslation();
  const { load, reload } = useLoad(loadStructure, target);
  return (
    <div className="flex h-full flex-col">
      <Heading target={target}>
        <RefreshButton onClick={reload} />
      </Heading>
      <div className="min-h-0 flex-1 overflow-auto">
        {load.kind === "loading" ? <Loading /> : null}
        {load.kind === "failed" ? (
          <Failed failure={load.failure} connectionId={target.connectionId} onRetry={reload} />
        ) : null}
        {load.kind === "ready" ? (
          <div className="flex flex-col gap-5 p-3">
            <Section title={t("structure.columnsTitle")} empty={load.value.columns.length === 0}>
              <Columns columns={load.value.columns} />
            </Section>
            <Section title={t("structure.indexesTitle")} empty={load.value.indexes.length === 0}>
              <Indexes indexes={load.value.indexes} />
            </Section>
            <Section
              title={t("structure.foreignKeysTitle")}
              empty={load.value.foreignKeys.length === 0}
            >
              <ForeignKeys foreignKeys={load.value.foreignKeys} />
            </Section>
          </div>
        ) : null}
      </div>
    </div>
  );
}

/** The `CREATE` statement of an object, as the server writes it, with a button that copies it. */
export function DdlView({ target }: { target: TabTarget }) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState(false);
  const [copyFailure, setCopyFailure] = useState<Failure | null>(null);
  const { load, reload } = useLoad(loadDdl, target);
  useEffect(() => {
    if (!copied) {
      return;
    }
    const timer = setTimeout(() => {
      setCopied(false);
    }, 2000);
    return () => {
      clearTimeout(timer);
    };
  }, [copied]);
  return (
    <div className="flex h-full flex-col">
      <Heading target={target}>
        <Button
          variant="outline"
          size="xs"
          disabled={load.kind !== "ready"}
          onClick={() => {
            if (load.kind === "ready") {
              navigator.clipboard.writeText(load.value).then(
                () => {
                  setCopyFailure(null);
                  setCopied(true);
                },
                (error: unknown) => {
                  setCopyFailure(failureOf(error));
                },
              );
            }
          }}
        >
          {copied ? <CheckIcon aria-hidden="true" /> : <CopyIcon aria-hidden="true" />}
          {copied ? t("ddl.copied") : t("ddl.copy")}
        </Button>
        <RefreshButton onClick={reload} />
      </Heading>
      <div className="min-h-0 flex-1 overflow-auto">
        {copyFailure === null ? null : (
          <div className="p-3 text-sm">
            <FailureMessage failure={copyFailure} />
          </div>
        )}
        {load.kind === "loading" ? <Loading /> : null}
        {load.kind === "failed" ? (
          <Failed failure={load.failure} connectionId={target.connectionId} onRetry={reload} />
        ) : null}
        {load.kind === "ready" ? (
          <pre
            aria-label={t("ddl.label", { name: target.name })}
            className="p-3 font-mono text-xs leading-relaxed whitespace-pre-wrap select-text"
          >
            {load.value}
          </pre>
        ) : null}
      </div>
    </div>
  );
}

/** The content of a tab. */
export function TabContent({ tab }: { tab: Tab }) {
  return tab.view === "structure" ? (
    <StructureView target={tab.target} />
  ) : (
    <DdlView target={tab.target} />
  );
}
