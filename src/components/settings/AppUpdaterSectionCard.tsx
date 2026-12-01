"use client";

import React from "react";
import { UseFormReturn } from "react-hook-form";
import { Icon } from "@iconify/react";
import {
  Badge,
  Button,
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  Switch,
} from "@min98/ui";
import { toast } from "sonner";
import { DEFAULT_GITHUB_RELEASE_URL } from "@/lib/tauriBridge";
import { useWinTheme } from "@/lib/WinThemeProvider";
import { AppSettingsFormValues } from "@/schemas/settings.schema";
import { useWinThemeStore } from "@/stores/useWinThemeStore";
import { parseError } from "@/utils/systemUtil";

interface AppUpdaterSectionCardProps {
  form: UseFormReturn<AppSettingsFormValues>;
  appVersion: string;
  onToggleAutoCheck?: (checked: boolean) => void;
}

export const AppUpdaterSectionCard: React.FC<AppUpdaterSectionCardProps> = ({
  form,
  appVersion,
  onToggleAutoCheck,
}) => {
  const { t } = useWinTheme();
  const busy = useWinThemeStore((s) => s.busy);
  const checkingUpdate = useWinThemeStore((s) => s.checkingUpdate);
  const installingUpdate = useWinThemeStore((s) => s.installingUpdate);
  const lastUpdateCheck = useWinThemeStore((s) => s.lastUpdateCheck);
  const checkAppUpdate = useWinThemeStore((s) => s.checkAppUpdate);
  const installAppUpdate = useWinThemeStore((s) => s.installAppUpdate);

  const handleCheckNow = async () => {
    try {
      const res = await checkAppUpdate(DEFAULT_GITHUB_RELEASE_URL, true);
      if (res.hasUpdate) {
        toast.info(
          t("message.updateAvailableToast", { version: res.latestVersion })
        );
      } else if (res.statusMessage.includes("404")) {
        toast.info(
          t("settings.updateNoReleaseBanner", { status: "HTTP 404" })
        );
      } else {
        toast.success(
          t("message.updateUpToDate", { version: res.currentVersion })
        );
      }
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleInstallNow = async () => {
    if (!lastUpdateCheck?.downloadUrl) return;
    try {
      await installAppUpdate(lastUpdateCheck);
      toast.success(
        t("message.updateInstallStarted", {
          version: lastUpdateCheck.latestVersion,
        })
      );
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  return (
    <Card className="border-border/80 bg-card/90">
      <CardHeader>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <CardTitle className="flex items-center gap-2 text-base">
            <Icon
              icon="lucide:arrow-down-to-line"
              className="size-4 text-primary"
            />
            <span>{t("settings.autoUpdateTitle")}</span>
          </CardTitle>
          <Badge variant="outline" className="font-mono text-[11px]">
            v{appVersion}
          </Badge>
        </div>
      </CardHeader>

      <CardContent className="space-y-3">
        <FormField
          control={form.control}
          name="autoCheckUpdates"
          render={({ field }) => (
            <FormItem className="flex items-center justify-between gap-3 rounded-xl border border-border/70 bg-background/55 p-3.5">
              <FormLabel className="text-xs font-semibold">
                {t("settings.autoCheckUpdatesLabel")}
              </FormLabel>
              <FormControl>
                <Switch
                  checked={field.value}
                  disabled={busy}
                  onCheckedChange={(checked) => {
                    field.onChange(checked);
                    onToggleAutoCheck?.(checked);
                  }}
                />
              </FormControl>
            </FormItem>
          )}
        />

        {lastUpdateCheck ? (
          <div className="rounded-xl border border-border/70 bg-background/60 p-3 text-xs">
            {lastUpdateCheck.hasUpdate ? (
              <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
                <div className="space-y-1">
                  <p className="font-semibold text-primary">
                    {t("settings.updateAvailableBanner", {
                      name: lastUpdateCheck.releaseName,
                      version: lastUpdateCheck.latestVersion,
                    })}
                  </p>
                  {lastUpdateCheck.releaseNotes ? (
                    <p className="line-clamp-2 text-[11px] text-muted-foreground">
                      {lastUpdateCheck.releaseNotes}
                    </p>
                  ) : null}
                </div>
                <Button
                  type="button"
                  size="sm"
                  disabled={installingUpdate || !lastUpdateCheck.downloadUrl}
                  tooltip={t("tooltip.installUpdateNow")}
                  onClick={() => void handleInstallNow()}
                  className="gap-1.5 rounded-xl text-xs"
                >
                  <Icon icon="lucide:download" className="size-3.5" />
                  <span>
                    {installingUpdate
                      ? t("settings.installingUpdateBtn")
                      : t("settings.installUpdateNowBtn", {
                          kind: lastUpdateCheck.installerKind.toUpperCase(),
                        })}
                  </span>
                </Button>
              </div>
            ) : (
              <p className="flex items-center gap-1.5 text-muted-foreground">
                <Icon icon="lucide:check" className="size-3.5 text-emerald-700 dark:text-emerald-400" />
                <span>
                  {lastUpdateCheck.statusMessage.includes("404")
                    ? t("settings.updateNoReleaseBanner", { status: "HTTP 404" })
                    : t("settings.updateUpToDateBanner", {
                        version: lastUpdateCheck.currentVersion,
                      })}
                </span>
              </p>
            )}
          </div>
        ) : null}

        <div className="flex flex-wrap items-center justify-end gap-2 pt-1">
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={checkingUpdate}
            tooltip={t("tooltip.checkUpdateNow")}
            onClick={() => void handleCheckNow()}
            className="gap-1.5 rounded-xl text-xs"
          >
            <Icon
              icon="lucide:refresh-cw"
              className={`size-3.5 ${checkingUpdate ? "animate-spin" : ""}`}
            />
            <span>
              {checkingUpdate
                ? t("settings.checkingUpdateBtn")
                : t("settings.checkUpdateNowBtn")}
            </span>
          </Button>
          <Button
            type="submit"
            size="sm"
            disabled={busy}
            tooltip={t("tooltip.saveAppSettings")}
            className="gap-1.5 rounded-xl text-xs"
          >
            <Icon icon="lucide:check" className="size-3.5" />
            <span>{t("settings.saveSettingsBtn")}</span>
          </Button>
        </div>
      </CardContent>
    </Card>
  );
};
