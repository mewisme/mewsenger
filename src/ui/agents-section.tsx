import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Separator } from "@/components/ui/separator";
import { useT } from "@/i18n";
import type { BoolPreference, PreferenceControls } from "@/ui/preferences";
import { SwitchRow } from "@/ui/setting-row";

interface McpInfo {
  running: boolean;
  url: string | null;
  token: string;
  stdio_command: string;
}

const COPIED_MS = 1500;

function CopyField({ id, label, value, secret }: {
  id: string;
  label: string;
  value: string;
  secret?: boolean;
}) {
  const t = useT();
  const [shown, setShown] = useState(false);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), COPIED_MS);
    return () => clearTimeout(timer);
  }, [copied]);

  return (
    <div className="flex flex-col gap-1.5">
      <Label htmlFor={id} className="text-sm font-medium">{label}</Label>
      <div className="flex items-center gap-2">
        <input id={id} readOnly value={value} type={secret && !shown ? "password" : "text"}
          className="h-8 min-w-0 flex-1 rounded-md border border-input bg-transparent px-2 font-mono text-xs" />
        {secret && (
          <Button type="button" variant="outline" size="sm" onClick={() => setShown((current) => !current)}>
            {shown ? t("agents.hide") : t("agents.show")}
          </Button>
        )}
        <Button type="button" variant="outline" size="sm" disabled={!value}
          onClick={() => { void navigator.clipboard.writeText(value).then(() => setCopied(true)).catch(() => {}); }}>
          {copied ? t("agents.copied") : t("agents.copy")}
        </Button>
      </div>
    </div>
  );
}

export function AgentsSection({ prefs, setPreference }: PreferenceControls) {
  const t = useT();
  const [info, setInfo] = useState<McpInfo | null>(null);
  const [failed, setFailed] = useState(false);
  const anyOn = Boolean(prefs && (prefs.mcp_read || prefs.mcp_act || prefs.mcp_send || prefs.mcp_destructive));

  // The server starts or stops a moment after a switch, so ask again then.
  useEffect(() => {
    let active = true;
    const ask = () => invoke<McpInfo>("mcp_info")
      .then((value) => { if (active) { setInfo(value); setFailed(false); } })
      .catch(() => { if (active) setFailed(true); });
    void ask();
    const timer = setTimeout(() => void ask(), 600);
    return () => { active = false; clearTimeout(timer); };
  }, [anyOn]);

  function regenerate() {
    invoke<McpInfo>("mcp_regenerate_token")
      .then((value) => { setInfo(value); setFailed(false); })
      .catch(() => setFailed(true));
  }

  const locked = prefs === null;
  const row = (pref: BoolPreference, id: string, label: string, hint: string, fallback: boolean, disabled = false) => (
    <SwitchRow id={id} label={label} hint={hint} checked={prefs?.[pref] ?? fallback}
      disabled={locked || disabled} onChange={(value) => setPreference(pref, value)} />
  );

  return (
    <>
      <Card>
        <CardHeader>
          <CardTitle>{t("agents.title")}</CardTitle>
          <CardDescription>{t("agents.hint")}</CardDescription>
        </CardHeader>
        <CardContent className="flex flex-col gap-4">
          {row("mcp_read", "pref-mcp-read", t("agents.read"), t("agents.readHint"), false)}
          {row("mcp_read_messages", "pref-mcp-read-messages", t("agents.readMessages"), t("agents.readMessagesHint"),
            false, !prefs?.mcp_read)}
          {row("mcp_act", "pref-mcp-act", t("agents.act"), t("agents.actHint"), false)}
          {row("mcp_send", "pref-mcp-send", t("agents.send"), t("agents.sendHint"), false)}
          {row("mcp_send_notice", "pref-mcp-send-notice", t("agents.sendNotice"), t("agents.sendNoticeHint"), true)}
          {row("mcp_destructive", "pref-mcp-destructive", t("agents.destructive"), t("agents.destructiveHint"), false)}
        </CardContent>
      </Card>
      <Card>
        <CardHeader>
          <CardTitle>{t("agents.connect")}</CardTitle>
          <CardDescription>{t("agents.connectHint")}</CardDescription>
        </CardHeader>
        <CardContent className="flex flex-col gap-4">
          <p role="status" aria-live="polite" className="text-sm text-muted-foreground">
            {failed ? t("agents.infoFailed") : info?.running ? t("agents.running") : t("agents.stopped")}
          </p>
          {info && (
            <>
              <CopyField id="mcp-url" label={t("agents.url")} value={info.url ?? ""} />
              <CopyField id="mcp-token" label={t("agents.token")} value={info.token} secret />
              <CopyField id="mcp-stdio" label={t("agents.stdio")} value={info.stdio_command} />
              <Separator />
              <div className="flex items-center justify-between gap-4">
                <p className="min-w-0 text-xs text-muted-foreground">{t("agents.regenerateHint")}</p>
                <Button type="button" variant="secondary" size="sm" className="shrink-0" onClick={regenerate}>
                  {t("agents.regenerate")}
                </Button>
              </div>
            </>
          )}
        </CardContent>
      </Card>
    </>
  );
}
