import { CircleCheckIcon, LoaderCircleIcon } from "lucide-react";
import { type ReactNode, type SyntheticEvent, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Modal } from "../components/Modal";
import { Button } from "../components/ui/button";
import type { ConnectionColor, TlsModeSetting } from "../ipc/bindings";
import { commands } from "../ipc/bindings";
import { FailureMessage } from "../ipc/FailureMessage";
import { type Failure, failureOf } from "../ipc/failure";
import { charCount } from "../lib/chars";
import { cn } from "../lib/utils";
import { COLOR_CLASSES, CONNECTION_COLORS } from "./colors";
import {
  cancelEditor,
  type ConnectionDraft,
  MAX_NAME_CHARS,
  saveConnection,
  setPendingKey,
  type TestReport,
  testConnection,
} from "./connection-actions";
import { type EditorTarget, useConnectionsStore } from "./connection-store";
import { inputClass, labelClass } from "./form";

export const DEFAULT_PORT = 3306;

const TLS_MODES: readonly TlsModeSetting[] = [
  "disabled",
  "preferred",
  "required",
  "verifyCa",
  "verifyIdentity",
];

/** The client key: as saved (or none), a file just chosen, or removed. */
type KeyState =
  { kind: "keep" } | { kind: "set"; token: string; fileName: string } | { kind: "clear" };

interface FormState {
  name: string;
  groupId: string;
  color: ConnectionColor | null;
  production: boolean;
  host: string;
  port: string;
  user: string;
  /** What is typed; empty keeps the saved password, or means none for a new connection. */
  password: string;
  /** Whether the saved password is removed on save. */
  removePassword: boolean;
  /** Whether the field for a new password is shown over a saved one. */
  changingPassword: boolean;
  database: string;
  tlsMode: TlsModeSetting;
  caFile: string | null;
  clientCert: string | null;
  key: KeyState;
}

type Field = "name" | "host" | "port" | "user" | "clientKey" | "clientCert";

type TestState =
  | { kind: "idle" }
  | { kind: "testing" }
  | { kind: "ok"; report: TestReport }
  | { kind: "failed"; failure: Failure };

function initialState(target: EditorTarget): FormState {
  if (target.kind === "create") {
    return {
      name: "",
      groupId: target.groupId ?? "",
      color: null,
      production: false,
      host: "localhost",
      port: String(DEFAULT_PORT),
      user: "",
      password: "",
      removePassword: false,
      changingPassword: false,
      database: "",
      tlsMode: "preferred",
      caFile: null,
      clientCert: null,
      key: { kind: "keep" },
    };
  }
  const { settings } = target.connection;
  return {
    name: settings.name,
    groupId: settings.groupId ?? "",
    color: settings.color,
    production: settings.production,
    host: settings.host,
    port: String(settings.port),
    user: settings.user,
    password: "",
    removePassword: false,
    changingPassword: false,
    database: settings.database ?? "",
    tlsMode: settings.tlsMode,
    caFile: settings.tlsCaFile,
    clientCert: settings.tlsClientCertFile,
    key: { kind: "keep" },
  };
}

function parsePort(text: string): number | null {
  if (!/^\d{1,5}$/.test(text.trim())) {
    return null;
  }
  const port = Number(text.trim());
  return port >= 1 && port <= 65535 ? port : null;
}

/** Whether the connection will have a client key after saving. */
function hasKey(form: FormState, savedKey: boolean): boolean {
  return form.key.kind === "set" || (form.key.kind === "keep" && savedKey);
}

/** The fields that are not filled in correctly, in the order of the form. */
function problems(form: FormState, savedKey: boolean): Field[] {
  const found: Field[] = [];
  if (form.name.trim() === "" || charCount(form.name.trim()) > MAX_NAME_CHARS) {
    found.push("name");
  }
  if (form.host.trim() === "") {
    found.push("host");
  }
  if (parsePort(form.port) === null) {
    found.push("port");
  }
  if (form.user === "") {
    found.push("user");
  }
  if (form.clientCert !== null && !hasKey(form, savedKey)) {
    found.push("clientKey");
  }
  if (form.clientCert === null && hasKey(form, savedKey)) {
    found.push("clientCert");
  }
  return found;
}

function draftOf(form: FormState, savedPassword: boolean): ConnectionDraft {
  const typed = form.password !== "";
  const password: ConnectionDraft["password"] =
    savedPassword && !form.changingPassword
      ? { kind: form.removePassword ? "clear" : "keep" }
      : typed
        ? { kind: "set", value: form.password }
        : { kind: "keep" };
  const clientKey: ConnectionDraft["clientKey"] =
    form.key.kind === "set" ? { kind: "set", token: form.key.token } : { kind: form.key.kind };
  return {
    settings: {
      name: form.name.trim(),
      groupId: form.groupId === "" ? null : form.groupId,
      color: form.color,
      production: form.production,
      host: form.host.trim(),
      port: parsePort(form.port) ?? DEFAULT_PORT,
      user: form.user,
      database: form.database.trim() === "" ? null : form.database.trim(),
      tlsMode: form.tlsMode,
      tlsCaFile: form.caFile,
      tlsClientCertFile: form.clientCert,
    },
    password,
    clientKey,
  };
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <fieldset className="grid grid-cols-[8rem_1fr] items-center gap-x-3 gap-y-2">
      <legend className="mb-2 text-xs font-semibold tracking-wide text-muted-foreground uppercase">
        {title}
      </legend>
      {children}
    </fieldset>
  );
}

function FieldError({ id, children }: { id: string; children: ReactNode }) {
  return (
    <p id={id} className="col-start-2 -mt-1 text-xs text-destructive">
      {children}
    </p>
  );
}

/** A certificate file: its path, or "None", with buttons to choose and clear it. */
function FileRow({
  label,
  path,
  hint,
  error,
  onChoose,
  onClear,
}: {
  label: string;
  path: string | null;
  hint?: string;
  error?: { id: string; text: string };
  onChoose: () => void;
  onClear: () => void;
}) {
  const { t } = useTranslation();
  const labelId = useId();
  return (
    <>
      <span id={labelId} className={labelClass}>
        {label}
      </span>
      <div
        role="group"
        aria-labelledby={labelId}
        aria-describedby={error?.id}
        className="flex min-w-0 items-center gap-2"
      >
        <span
          title={path ?? undefined}
          className={cn(
            "min-w-0 flex-1 truncate text-sm select-text",
            path === null && "text-muted-foreground",
          )}
        >
          {path ?? t("connections.dialog.none")}
        </span>
        <Button
          type="button"
          variant="outline"
          size="xs"
          aria-label={`${t("connections.dialog.choose")} ${label}`}
          onClick={onChoose}
        >
          {t("connections.dialog.choose")}
        </Button>
        {path === null ? null : (
          <Button
            type="button"
            variant="ghost"
            size="xs"
            aria-label={`${t("connections.dialog.clear")} ${label}`}
            onClick={onClear}
          >
            {t("connections.dialog.clear")}
          </Button>
        )}
      </div>
      {hint === undefined ? null : (
        <p className="col-start-2 -mt-1 text-xs text-muted-foreground">{hint}</p>
      )}
      {error === undefined ? null : <FieldError id={error.id}>{error.text}</FieldError>}
    </>
  );
}

function ConnectionForm({ target }: { target: EditorTarget }) {
  const { t } = useTranslation();
  const groups = useConnectionsStore((state) => state.groups);
  const existing = target.kind === "edit" ? target.connection : null;
  const savedPassword = existing?.hasPassword ?? false;
  const savedKey = existing?.hasClientKey ?? false;
  const [form, setForm] = useState(() => initialState(target));
  const [shown, setShown] = useState<Field[]>([]);
  const [test, setTest] = useState<TestState>({ kind: "idle" });
  const [failure, setFailure] = useState<Failure | null>(null);
  const [saving, setSaving] = useState(false);
  const formRef = useRef<HTMLFormElement>(null);
  const ids = {
    name: useId(),
    group: useId(),
    host: useId(),
    port: useId(),
    user: useId(),
    password: useId(),
    database: useId(),
    tlsMode: useId(),
    error: useId(),
  };

  const update = (change: Partial<FormState>) => {
    setForm((current) => ({ ...current, ...change }));
    setTest({ kind: "idle" });
  };

  const invalid = (field: Field) => shown.includes(field);
  const errorId = (field: Field) => `${ids.error}-${field}`;
  const describedBy = (field: Field) => (invalid(field) ? errorId(field) : undefined);

  /** Shows the problems and focuses the first one. Returns whether the form can be sent. */
  const check = (): boolean => {
    const found = problems(form, savedKey);
    setShown(found);
    const first = found[0];
    if (first !== undefined) {
      formRef.current?.querySelector<HTMLElement>(`[data-field="${first}"]`)?.focus();
    }
    return found.length === 0;
  };

  const setKey = (key: KeyState) => {
    setPendingKey(key.kind === "set" ? key.token : null);
    update({ key });
  };

  const chooseCertificate = (which: "caFile" | "clientCert") => {
    setFailure(null);
    commands
      .chooseCertificateFile(
        which === "caFile"
          ? t("connections.dialog.chooseCaTitle")
          : t("connections.dialog.chooseCertTitle"),
        t("connections.dialog.pemFiles"),
      )
      .then(
        (path) => {
          if (path !== null) {
            update(which === "caFile" ? { caFile: path } : { clientCert: path });
          }
        },
        (error: unknown) => {
          setFailure(failureOf(error));
        },
      );
  };

  const chooseKey = () => {
    setFailure(null);
    commands
      .chooseClientKey(t("connections.dialog.chooseKeyTitle"), t("connections.dialog.pemFiles"))
      .then(
        (chosen) => {
          if (chosen !== null) {
            setKey({ kind: "set", token: chosen.token, fileName: chosen.fileName });
          }
        },
        (error: unknown) => {
          setFailure(failureOf(error));
        },
      );
  };

  const runTest = () => {
    setFailure(null);
    if (!check()) {
      return;
    }
    setTest({ kind: "testing" });
    testConnection(draftOf(form, savedPassword), existing?.id ?? null).then(
      (report) => {
        setTest({ kind: "ok", report });
      },
      (error: unknown) => {
        setTest({ kind: "failed", failure: failureOf(error) });
      },
    );
  };

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    setFailure(null);
    if (!check()) {
      return;
    }
    setSaving(true);
    saveConnection(draftOf(form, savedPassword), existing?.id ?? null).then(
      () => undefined,
      (error: unknown) => {
        setSaving(false);
        setFailure(failureOf(error));
      },
    );
  };

  const busy = saving || test.kind === "testing";
  const invalidText: Record<Field, string> = {
    name: t("connections.dialog.invalid.name"),
    host: t("connections.dialog.invalid.host"),
    port: t("connections.dialog.invalid.port"),
    user: t("connections.dialog.invalid.user"),
    clientKey: t("connections.dialog.invalid.clientKey"),
    clientCert: t("connections.dialog.invalid.clientCert"),
  };
  const fieldError = (field: Field) =>
    invalid(field) ? <FieldError id={errorId(field)}>{invalidText[field]}</FieldError> : null;
  const inputProps = (field: Field) => ({
    "data-field": field,
    "aria-invalid": invalid(field),
    "aria-describedby": describedBy(field),
  });

  return (
    <form ref={formRef} noValidate className="flex min-h-0 flex-col gap-4" onSubmit={submit}>
      <div className="flex min-h-0 flex-col gap-5 overflow-y-auto pr-1">
        <Section title={t("connections.dialog.general")}>
          <label htmlFor={ids.name} className={labelClass}>
            {t("connections.dialog.name")}
          </label>
          <input
            id={ids.name}
            className={inputClass}
            value={form.name}
            maxLength={MAX_NAME_CHARS * 2}
            autoComplete="off"
            spellCheck={false}
            {...inputProps("name")}
            onChange={(event) => {
              update({ name: event.target.value });
            }}
          />
          {fieldError("name")}
          <label htmlFor={ids.group} className={labelClass}>
            {t("connections.dialog.group")}
          </label>
          <select
            id={ids.group}
            className={inputClass}
            value={form.groupId}
            onChange={(event) => {
              update({ groupId: event.target.value });
            }}
          >
            <option value="">{t("connections.dialog.noGroup")}</option>
            {groups.map((group) => (
              <option key={group.id} value={group.id}>
                {group.name}
              </option>
            ))}
          </select>
          <span className={labelClass}>{t("connections.dialog.color")}</span>
          <div
            role="radiogroup"
            aria-label={t("connections.dialog.color")}
            className="flex flex-wrap items-center gap-2"
          >
            {([null, ...CONNECTION_COLORS] as const).map((color) => (
              <label
                key={color ?? "none"}
                title={t(`connections.colors.${color ?? "none"}`)}
                className="relative flex"
              >
                <input
                  type="radio"
                  name="color"
                  className="peer sr-only"
                  aria-label={t(`connections.colors.${color ?? "none"}`)}
                  checked={form.color === color}
                  onChange={() => {
                    update({ color });
                  }}
                />
                <span
                  aria-hidden="true"
                  className={cn(
                    "size-5 rounded-full border-2 border-transparent peer-checked:border-foreground peer-focus-visible:ring-[3px] peer-focus-visible:ring-ring/50",
                    color === null
                      ? "bg-[linear-gradient(135deg,transparent_45%,var(--color-muted-foreground)_45%,var(--color-muted-foreground)_55%,transparent_55%)] outline outline-1 -outline-offset-4 outline-muted-foreground"
                      : COLOR_CLASSES[color],
                  )}
                />
              </label>
            ))}
          </div>
          <span className={labelClass}>{t("connections.dialog.production")}</span>
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={form.production}
              onChange={(event) => {
                update({ production: event.target.checked });
              }}
            />
            <span className="text-xs text-muted-foreground">
              {t("connections.dialog.productionHint")}
            </span>
          </label>
        </Section>

        <Section title={t("connections.dialog.server")}>
          <label htmlFor={ids.host} className={labelClass}>
            {t("connections.dialog.host")}
          </label>
          <div className="flex min-w-0 items-center gap-2">
            <input
              id={ids.host}
              className={inputClass}
              value={form.host}
              autoComplete="off"
              spellCheck={false}
              autoCapitalize="off"
              {...inputProps("host")}
              onChange={(event) => {
                update({ host: event.target.value });
              }}
            />
            <label htmlFor={ids.port} className={cn(labelClass, "shrink-0")}>
              {t("connections.dialog.port")}
            </label>
            <input
              id={ids.port}
              className={cn(inputClass, "w-20 shrink-0")}
              inputMode="numeric"
              value={form.port}
              autoComplete="off"
              {...inputProps("port")}
              onChange={(event) => {
                update({ port: event.target.value });
              }}
            />
          </div>
          {fieldError("host")}
          {fieldError("port")}
          <label htmlFor={ids.user} className={labelClass}>
            {t("connections.dialog.user")}
          </label>
          <input
            id={ids.user}
            className={inputClass}
            value={form.user}
            autoComplete="off"
            spellCheck={false}
            autoCapitalize="off"
            {...inputProps("user")}
            onChange={(event) => {
              update({ user: event.target.value });
            }}
          />
          {fieldError("user")}
          <label htmlFor={ids.password} className={labelClass}>
            {t("connections.dialog.password")}
          </label>
          {savedPassword && !form.changingPassword ? (
            <div className="flex min-w-0 items-center gap-2">
              <span id={ids.password} className="min-w-0 flex-1 truncate text-sm">
                {form.removePassword
                  ? t("connections.dialog.passwordRemoved")
                  : t("connections.dialog.passwordSaved")}
              </span>
              {form.removePassword ? (
                <Button
                  type="button"
                  variant="outline"
                  size="xs"
                  onClick={() => {
                    update({ removePassword: false });
                  }}
                >
                  {t("connections.dialog.undo")}
                </Button>
              ) : (
                <>
                  <Button
                    type="button"
                    variant="outline"
                    size="xs"
                    onClick={() => {
                      update({ changingPassword: true });
                    }}
                  >
                    {t("connections.dialog.change")}
                  </Button>
                  <Button
                    type="button"
                    variant="ghost"
                    size="xs"
                    onClick={() => {
                      update({ removePassword: true });
                    }}
                  >
                    {t("connections.dialog.remove")}
                  </Button>
                </>
              )}
            </div>
          ) : (
            <input
              id={ids.password}
              type="password"
              className={inputClass}
              value={form.password}
              autoComplete="new-password"
              autoFocus={form.changingPassword}
              onChange={(event) => {
                update({ password: event.target.value });
              }}
            />
          )}
          <label htmlFor={ids.database} className={labelClass}>
            {t("connections.dialog.database")}
          </label>
          <input
            id={ids.database}
            className={inputClass}
            value={form.database}
            placeholder={t("connections.dialog.optional")}
            autoComplete="off"
            spellCheck={false}
            autoCapitalize="off"
            onChange={(event) => {
              update({ database: event.target.value });
            }}
          />
        </Section>

        <Section title={t("connections.dialog.tls")}>
          <label htmlFor={ids.tlsMode} className={labelClass}>
            {t("connections.dialog.tlsMode")}
          </label>
          <select
            id={ids.tlsMode}
            className={inputClass}
            value={form.tlsMode}
            onChange={(event) => {
              update({ tlsMode: event.target.value as TlsModeSetting });
            }}
          >
            {TLS_MODES.map((mode) => (
              <option key={mode} value={mode}>
                {t(`connections.dialog.tlsModes.${mode}`)}
              </option>
            ))}
          </select>
          <FileRow
            label={t("connections.dialog.caFile")}
            path={form.caFile}
            hint={t("connections.dialog.caFileHint")}
            onChoose={() => {
              chooseCertificate("caFile");
            }}
            onClear={() => {
              update({ caFile: null });
            }}
          />
          <FileRow
            label={t("connections.dialog.clientCert")}
            path={form.clientCert}
            {...(invalid("clientCert")
              ? { error: { id: errorId("clientCert"), text: invalidText.clientCert } }
              : {})}
            onChoose={() => {
              chooseCertificate("clientCert");
            }}
            onClear={() => {
              update({ clientCert: null });
            }}
          />
          <span className={labelClass}>{t("connections.dialog.clientKey")}</span>
          <div
            role="group"
            aria-label={t("connections.dialog.clientKey")}
            aria-describedby={describedBy("clientKey")}
            data-field="clientKey"
            tabIndex={-1}
            className="flex min-w-0 items-center gap-2 outline-none"
          >
            <span className="min-w-0 flex-1 truncate text-sm">
              {form.key.kind === "set"
                ? form.key.fileName
                : form.key.kind === "clear"
                  ? t("connections.dialog.keyRemoved")
                  : savedKey
                    ? t("connections.dialog.keySaved")
                    : t("connections.dialog.none")}
            </span>
            {form.key.kind === "clear" ? (
              <Button
                type="button"
                variant="outline"
                size="xs"
                onClick={() => {
                  setKey({ kind: "keep" });
                }}
              >
                {t("connections.dialog.undo")}
              </Button>
            ) : (
              <>
                <Button
                  type="button"
                  variant="outline"
                  size="xs"
                  aria-label={`${t("connections.dialog.choose")} ${t("connections.dialog.clientKey")}`}
                  onClick={chooseKey}
                >
                  {t("connections.dialog.choose")}
                </Button>
                {form.key.kind === "set" ? (
                  <Button
                    type="button"
                    variant="ghost"
                    size="xs"
                    aria-label={`${t("connections.dialog.clear")} ${t("connections.dialog.clientKey")}`}
                    onClick={() => {
                      setKey({ kind: "keep" });
                    }}
                  >
                    {t("connections.dialog.clear")}
                  </Button>
                ) : savedKey ? (
                  <Button
                    type="button"
                    variant="ghost"
                    size="xs"
                    aria-label={`${t("connections.dialog.remove")} ${t("connections.dialog.clientKey")}`}
                    onClick={() => {
                      setKey({ kind: "clear" });
                    }}
                  >
                    {t("connections.dialog.remove")}
                  </Button>
                ) : null}
              </>
            )}
          </div>
          {fieldError("clientKey")}
        </Section>
      </div>

      <div aria-live="polite" className="min-h-5">
        {test.kind === "testing" ? (
          <p role="status" className="flex items-center gap-2">
            <LoaderCircleIcon aria-hidden="true" className="size-4 animate-spin" />
            {t("connections.dialog.testing")}
          </p>
        ) : test.kind === "ok" ? (
          <div role="status" className="flex gap-2">
            <CircleCheckIcon aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-primary" />
            <div className="space-y-1 select-text">
              <p>
                {t("connections.dialog.testOk", {
                  server: test.report.server,
                  version: test.report.version,
                  ms: test.report.elapsedMs,
                })}
              </p>
              <p className="text-xs text-muted-foreground">
                {test.report.tlsVersion === null
                  ? t("connections.dialog.tlsOff")
                  : t("connections.dialog.tlsOn", {
                      version: test.report.tlsVersion,
                      cipher: test.report.tlsCipher ?? "",
                    })}
              </p>
            </div>
          </div>
        ) : test.kind === "failed" ? (
          <FailureMessage failure={test.failure} />
        ) : null}
      </div>
      {failure === null ? null : <FailureMessage failure={failure} />}

      <div className="flex items-center gap-2">
        <Button type="button" variant="outline" size="sm" disabled={busy} onClick={runTest}>
          {t("connections.dialog.test")}
        </Button>
        <span className="flex-1" />
        <Button type="button" variant="outline" size="sm" disabled={saving} onClick={cancelEditor}>
          {t("common.cancel")}
        </Button>
        <Button type="submit" size="sm" disabled={busy}>
          {t("common.save")}
        </Button>
      </div>
    </form>
  );
}

/**
 * The connection dialog (T2.5): name, group, color and production mark; host, port, user, password and default
 * database; the TLS mode and its files. "Test connection" connects with what is in the form. Passwords and the client
 * key go to Rust only to be stored or tested; the dialog never receives a stored one back (R6).
 */
export function ConnectionDialog() {
  const { t } = useTranslation();
  const target = useConnectionsStore((state) => state.editor);
  const formKey =
    target === null ? "closed" : target.kind === "edit" ? target.connection.id : "new";
  return (
    <Modal
      open={target !== null}
      onClose={cancelEditor}
      title={
        target?.kind === "edit"
          ? t("connections.dialog.editTitle")
          : t("connections.dialog.createTitle")
      }
      className="w-[min(40rem,92vw)]"
    >
      {target === null ? null : <ConnectionForm key={formKey} target={target} />}
    </Modal>
  );
}
