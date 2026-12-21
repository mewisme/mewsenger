import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import {
  Select, SelectContent, SelectItem, SelectTrigger, SelectValue,
} from "@/components/ui/select";
import { Label } from "@/components/ui/label";
import { Separator } from "@/components/ui/separator";
import { useT } from "@/i18n";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { UPDATE_MODES, UPDATE_SCHEDULES, type PreferenceControls, type UpdateSchedule } from "@/ui/preferences";
import { SettingRow } from "@/ui/setting-row";
import { updateActionable, updateTooltip } from "@/ui/status-types";
import { useUpdate } from "@/ui/use-update";

export function UpdatesSection({ prefs, setChoice, setSchedule }: PreferenceControls) {
  const t = useT();
  const { update, act } = useUpdate();
  const unconfigured = update.state === "unconfigured";
  const locked = prefs === null || unconfigured;
  const mode = prefs?.update_mode ?? "notify";
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t("updates.title")}</CardTitle>
        <CardDescription>{t("updates.hint")}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        <div className="flex items-center justify-between gap-4">
          <p role="status" aria-live="polite" className="min-w-0 text-sm text-muted-foreground">
            {updateTooltip(update, t)}
          </p>
          <Button type="button" variant="secondary" size="sm" className="shrink-0" onClick={act}
            disabled={!updateActionable(update)}>
            {update.state === "available" ? t("updates.install") : t("updates.check")}
          </Button>
        </div>
        {unconfigured && <p className="text-xs text-muted-foreground">{t("updates.unconfiguredNote")}</p>}
        <Separator />
        <div className="flex flex-col gap-2">
          <Label id="update-mode-label" className="text-sm font-medium">{t("updates.mode")}</Label>
          <ToggleGroup type="single" variant="outline" size="sm" value={mode} aria-labelledby="update-mode-label"
            disabled={locked} className="flex-wrap justify-start"
            onValueChange={(value) => { if (value) setChoice("update_mode", value); }}>
            {UPDATE_MODES.map((value) => (
              <ToggleGroupItem key={value} value={value}>{t(`updates.mode.${value}`)}</ToggleGroupItem>
            ))}
          </ToggleGroup>
          <p className="text-xs text-muted-foreground">{t(`updates.modeHint.${mode}`)}</p>
        </div>
        <SettingRow id="pref-update-schedule" label={t("updates.schedule")} hint={t("updates.scheduleHint")}>
          <Select value={prefs?.update_schedule ?? "daily"} disabled={locked || mode === "manual"}
            onValueChange={(value) => setSchedule(value as UpdateSchedule)}>
            <SelectTrigger id="pref-update-schedule" aria-label={t("updates.schedule")} className="w-40">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {UPDATE_SCHEDULES.map((value) => (
                <SelectItem key={value} value={value}>{t(`updates.schedule.${value}`)}</SelectItem>
              ))}
            </SelectContent>
          </Select>
        </SettingRow>
      </CardContent>
    </Card>
  );
}
