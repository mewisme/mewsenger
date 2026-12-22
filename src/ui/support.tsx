import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import {
  Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle,
} from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { useT } from "@/i18n";
import { SettingRow } from "@/ui/setting-row";

/** What diagnostics and telemetry allow right now (the Rust side decides). */
export interface SupportState {
  telemetry_available: boolean;
  /** Null until the user has answered. */
  telemetry: boolean | null;
  ask_consent: boolean;
  upload_available: boolean;
  unclean_exit: boolean;
}

interface Report {
  bytes: number;
  files: { path: string; bytes: number; truncated: boolean; text: string }[];
}

const DESCRIPTION_LIMIT = 4000;

function isState(value: unknown): value is SupportState {
  return typeof value === "object" && value !== null &&
    typeof (value as SupportState).telemetry_available === "boolean";
}

export interface Support {
  /** Null until the backend has answered. */
  state: SupportState | null;
  setConsent: (allowed: boolean) => void;
  dismiss: () => void;
}

/** The support state and the commands that change it; `onFailure` runs when a change is refused. */
export function useSupport(onFailure: () => void): Support {
  const [state, setState] = useState<SupportState | null>(null);

  useEffect(() => {
    let active = true;
    let detach: (() => void) | undefined;
    const accept = (value: unknown) => { if (active && isState(value)) setState(value); };
    void listen<SupportState>("support-changed", (event) => accept(event.payload))
      .then((unlisten) => {
        if (active) detach = unlisten;
        else unlisten();
      }).catch(() => { /* The initial read below still works. */ });
    void invoke<SupportState>("get_support_state")
      .then(accept)
      .catch(() => { /* Without an answer nothing about support is offered. */ });
    return () => {
      active = false;
      detach?.();
    };
  }, []);

  function change(command: string, args?: Record<string, unknown>) {
    invoke<SupportState>(command, args)
      .then((value) => { if (isState(value)) setState(value); })
      .catch(onFailure);
  }

  return {
    state,
    setConsent: (allowed: boolean) => change("set_telemetry_consent", { allowed }),
    dismiss: () => change("dismiss_support_notice"),
  };
}

export function SupportNotices({ support, onReport }: {
  support: Support;
  onReport: () => void;
}) {
  const t = useT();
  const { state, setConsent, dismiss } = support;
  return (
    <>
      {state?.unclean_exit && (
        <Card>
          <CardHeader>
            <CardTitle>{t("support.uncleanTitle")}</CardTitle>
            <CardDescription>{t("support.uncleanBody")}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-wrap gap-2">
            <Button type="button" size="sm" onClick={onReport}>{t("support.createReport")}</Button>
            <Button type="button" size="sm" variant="ghost" onClick={dismiss}>{t("support.dismiss")}</Button>
          </CardContent>
        </Card>
      )}
      {state?.ask_consent && (
        <Card>
          <CardHeader>
            <CardTitle>{t("support.consentTitle")}</CardTitle>
            <CardDescription>{t("support.consentBody")}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-wrap gap-2">
            <Button type="button" size="sm" onClick={() => setConsent(true)}>{t("support.allow")}</Button>
            <Button type="button" size="sm" variant="secondary" onClick={() => setConsent(false)}>
              {t("support.decline")}
            </Button>
          </CardContent>
        </Card>
      )}
    </>
  );
}

export function ReportRow({ onReport }: { onReport: () => void }) {
  const t = useT();
  return (
    <Card>
      <CardContent>
        <SettingRow id="report-problem" label={t("report.title")} hint={t("report.hint")}>
          <Button id="report-problem" type="button" variant="secondary" size="sm" onClick={onReport}>
            {t("support.createReport")}
          </Button>
        </SettingRow>
      </CardContent>
    </Card>
  );
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

/** Shows everything a report contains before it leaves the app. Mount it to open it. */
export function ReportDialog({ uploadAvailable, onClose }: { uploadAvailable: boolean; onClose: () => void }) {
  const t = useT();
  const [report, setReport] = useState<Report | null>(null);
  const [description, setDescription] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [reportId, setReportId] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    let active = true;
    void invoke<Report>("create_report")
      .then((value) => { if (active) setReport(value); })
      .catch(() => { if (active) setError(t("report.createFailed")); });
    return () => { active = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  function save() {
    setBusy(true);
    setError(null);
    setSaved(false);
    invoke<boolean>("save_report", { description })
      .then(setSaved)
      .catch(() => setError(t("report.saveFailed")))
      .finally(() => setBusy(false));
  }

  function send() {
    setBusy(true);
    setError(null);
    invoke<{ report_id: string }>("send_report", { description })
      .then((value) => setReportId(value.report_id))
      .catch(() => setError(t("report.sendFailed")))
      .finally(() => setBusy(false));
  }

  function copyId(id: string) {
    navigator.clipboard.writeText(id)
      .then(() => setCopied(true))
      .catch(() => setError(t("general.copyFailed")));
  }

  return (
    <Dialog open onOpenChange={(open) => { if (!open) onClose(); }}>
      <DialogContent showCloseButton={false} className="flex max-h-[90vh] flex-col sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{t("report.title")}</DialogTitle>
          <DialogDescription>{t("report.body")}</DialogDescription>
        </DialogHeader>
        <div className="flex min-h-0 flex-col gap-3 overflow-y-auto">
          <div className="flex flex-col gap-1">
            <Label htmlFor="report-description">{t("report.description")}</Label>
            <textarea id="report-description" rows={3} maxLength={DESCRIPTION_LIMIT} value={description}
              onChange={(event) => setDescription(event.target.value)}
              className="w-full shrink-0 resize-y rounded-md border border-input bg-background p-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring" />
          </div>
          {report ? (
            <>
              <p className="text-xs text-muted-foreground">{t("report.total", { size: formatBytes(report.bytes) })}</p>
              <ul className="flex flex-col gap-3">
                {report.files.map((file) => (
                  <li key={file.path} className="flex flex-col gap-1">
                    <p className="text-xs font-medium break-all">
                      {file.path}
                      <span className="font-normal text-muted-foreground">
                        {" "}· {formatBytes(file.bytes)}{file.truncated && ` · ${t("report.truncated")}`}
                      </span>
                    </p>
                    <pre aria-label={file.path} tabIndex={0}
                      className="max-h-32 overflow-auto rounded-md bg-muted p-2 text-xs">{file.text}</pre>
                  </li>
                ))}
              </ul>
            </>
          ) : !error && <p role="status" className="text-xs text-muted-foreground">{t("report.creating")}</p>}
        </div>
        {saved && <p role="status" className="text-xs text-muted-foreground">{t("report.saved")}</p>}
        {reportId !== null && (
          <div role="status" className="flex flex-col gap-1 text-xs">
            <div className="flex items-center gap-2">
              <span className="min-w-0 break-all">{t("report.sent", { id: reportId })}</span>
              <Button type="button" variant="outline" size="sm" onClick={() => copyId(reportId)}>
                {copied ? t("agents.copied") : t("agents.copy")}
              </Button>
            </div>
            <p className="text-muted-foreground">{t("report.retention")}</p>
          </div>
        )}
        {error && <p role="alert" className="text-xs text-destructive">{error}</p>}
        <DialogFooter>
          <Button type="button" variant="ghost" onClick={onClose}>{t("panel.close")}</Button>
          <Button type="button" variant={uploadAvailable ? "secondary" : "default"}
            disabled={report === null || busy} onClick={save}>
            {t("report.save")}
          </Button>
          {uploadAvailable && reportId === null && (
            <Button type="button" disabled={report === null || busy} onClick={send}>{t("report.send")}</Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
