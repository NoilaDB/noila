// The data tab's filters and sort (T3.3, ADR-0031): the sort, the filter builder's conditions, and the user's own SQL
// condition. The panel edits a copy; Apply passes it to the tab, which loads the first page again.

import { FilterXIcon, PlusIcon, XIcon } from "lucide-react";
import { type SyntheticEvent, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../components/ui/button";
import { inputClass, labelClass } from "../connections/form";
import type { FilterOperatorItem, ResultColumnItem } from "../ipc/bindings";
import {
  EMPTY_QUERY,
  type FilterDraft,
  needsValue,
  newFilter,
  operatorsFor,
  type Query,
  valueProblem,
} from "./browse-model";

interface FilterPanelProps {
  id: string;
  columns: readonly ResultColumnItem[];
  query: Query;
  onApply: (query: Query) => void;
}

export function FilterPanel({ id, columns, query, onApply }: FilterPanelProps) {
  const { t } = useTranslation();
  const ids = useId();
  const [draft, setDraft] = useState<Query>(query);
  const [nextId, setNextId] = useState(
    () => Math.max(0, ...query.filters.map((filter) => filter.id)) + 1,
  );
  const [checked, setChecked] = useState(false);
  const typeOf = (name: string) => columns.find((column) => column.name === name)?.typeName ?? "";

  const update = (filterId: number, change: Partial<FilterDraft>) => {
    setDraft((current) => ({
      ...current,
      filters: current.filters.map((filter) => {
        if (filter.id !== filterId) {
          return filter;
        }
        const next = { ...filter, ...change };
        // Another column may not take the operator: it starts again with the column's first.
        const operators = operatorsFor(typeOf(next.column));
        return operators.includes(next.operator)
          ? next
          : { ...next, operator: operators[0] ?? "isNull" };
      }),
    }));
  };

  const problems = draft.filters.map((filter) => valueProblem(filter, typeOf(filter.column)));

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    setChecked(true);
    if (problems.every((problem) => problem === null)) {
      onApply(draft);
    }
  };

  return (
    <form
      id={id}
      aria-label={t("data.filterPanel")}
      noValidate
      className="flex shrink-0 flex-col gap-3 border-b bg-muted/30 px-3 py-2 text-sm"
      onSubmit={submit}
    >
      <div className="flex flex-wrap items-end gap-2">
        <div className="flex min-w-40 flex-col gap-1">
          <label htmlFor={`${ids}-sort`} className={labelClass}>
            {t("data.sortBy")}
          </label>
          <select
            id={`${ids}-sort`}
            className={inputClass}
            value={draft.sort?.column ?? ""}
            onChange={(event) => {
              const column = event.target.value;
              setDraft((current) => ({
                ...current,
                sort:
                  column === "" ? null : { column, descending: current.sort?.descending ?? false },
              }));
            }}
          >
            <option value="">{t("data.noSort")}</option>
            {columns.map((column) => (
              <option key={column.name} value={column.name}>
                {column.name}
              </option>
            ))}
          </select>
        </div>
        <div className="flex min-w-32 flex-col gap-1">
          <label htmlFor={`${ids}-direction`} className={labelClass}>
            {t("data.direction")}
          </label>
          <select
            id={`${ids}-direction`}
            className={inputClass}
            disabled={draft.sort === null}
            value={draft.sort?.descending === true ? "descending" : "ascending"}
            onChange={(event) => {
              const descending = event.target.value === "descending";
              setDraft((current) => ({
                ...current,
                sort: current.sort === null ? null : { ...current.sort, descending },
              }));
            }}
          >
            <option value="ascending">{t("data.ascending")}</option>
            <option value="descending">{t("data.descending")}</option>
          </select>
        </div>
      </div>

      <fieldset className="flex flex-col gap-2">
        <legend className={`${labelClass} mb-1`}>{t("data.filters")}</legend>
        {draft.filters.length > 1 ? (
          <div className="flex items-center gap-2">
            <label htmlFor={`${ids}-match`} className={labelClass}>
              {t("data.match")}
            </label>
            <select
              id={`${ids}-match`}
              className={`${inputClass} w-auto`}
              value={draft.matchAny ? "any" : "all"}
              onChange={(event) => {
                const matchAny = event.target.value === "any";
                setDraft((current) => ({ ...current, matchAny }));
              }}
            >
              <option value="all">{t("data.matchAll")}</option>
              <option value="any">{t("data.matchAny")}</option>
            </select>
          </div>
        ) : null}
        {draft.filters.map((filter, index) => {
          const number = index + 1;
          const problem = checked ? (problems[index] ?? null) : null;
          const errorId = `${ids}-problem-${String(filter.id)}`;
          return (
            <div key={filter.id} className="flex flex-col gap-1">
              <div className="flex flex-wrap items-center gap-2">
                <select
                  aria-label={t("data.filterColumn", { number })}
                  className={`${inputClass} w-44`}
                  value={filter.column}
                  onChange={(event) => {
                    update(filter.id, { column: event.target.value });
                  }}
                >
                  {columns.map((column) => (
                    <option key={column.name} value={column.name}>
                      {column.name}
                    </option>
                  ))}
                </select>
                <select
                  aria-label={t("data.filterOperator", { number })}
                  className={`${inputClass} w-44`}
                  value={filter.operator}
                  onChange={(event) => {
                    update(filter.id, { operator: event.target.value as FilterOperatorItem });
                  }}
                >
                  {operatorsFor(typeOf(filter.column)).map((operator) => (
                    <option key={operator} value={operator}>
                      {t(`data.operators.${operator}`)}
                    </option>
                  ))}
                </select>
                {needsValue(filter.operator) ? (
                  <input
                    aria-label={t("data.filterValue", { number })}
                    className={`${inputClass} min-w-40 flex-1`}
                    value={filter.value}
                    autoComplete="off"
                    spellCheck={false}
                    aria-invalid={problem === null ? undefined : true}
                    aria-describedby={problem === null ? undefined : errorId}
                    onChange={(event) => {
                      update(filter.id, { value: event.target.value });
                    }}
                  />
                ) : (
                  <span className="flex-1" />
                )}
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  aria-label={t("data.removeFilter", { number })}
                  onClick={() => {
                    setDraft((current) => ({
                      ...current,
                      filters: current.filters.filter((other) => other.id !== filter.id),
                    }));
                  }}
                >
                  <XIcon aria-hidden="true" />
                </Button>
              </div>
              {problem === null ? null : (
                <p id={errorId} className="text-xs text-destructive">
                  {t(`data.problems.${problem}`)}
                </p>
              )}
            </div>
          );
        })}
        <Button
          type="button"
          variant="outline"
          size="xs"
          className="self-start"
          disabled={columns.length === 0}
          onClick={() => {
            const first = columns[0];
            if (first !== undefined) {
              setDraft((current) => ({
                ...current,
                filters: [...current.filters, newFilter(nextId, first)],
              }));
              setNextId((value) => value + 1);
            }
          }}
        >
          <PlusIcon aria-hidden="true" />
          {t("data.addFilter")}
        </Button>
      </fieldset>

      <div className="flex flex-col gap-1">
        <label htmlFor={`${ids}-condition`} className={labelClass}>
          {t("data.condition")}
        </label>
        <input
          id={`${ids}-condition`}
          className={`${inputClass} font-mono`}
          value={draft.condition}
          placeholder="id > 100 AND name LIKE 'A%'"
          autoComplete="off"
          spellCheck={false}
          aria-describedby={`${ids}-condition-hint`}
          onChange={(event) => {
            const condition = event.target.value;
            setDraft((current) => ({ ...current, condition }));
          }}
        />
        <p id={`${ids}-condition-hint`} className="text-xs text-muted-foreground">
          {t("data.conditionHint")}
        </p>
      </div>

      <div className="flex gap-2">
        <Button type="submit" size="xs">
          {t("data.apply")}
        </Button>
        <Button
          type="button"
          variant="outline"
          size="xs"
          onClick={() => {
            setDraft(EMPTY_QUERY);
            setChecked(false);
            onApply(EMPTY_QUERY);
          }}
        >
          <FilterXIcon aria-hidden="true" />
          {t("data.clear")}
        </Button>
      </div>
    </form>
  );
}
