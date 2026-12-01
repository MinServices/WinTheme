"use client";

import React, { useState } from "react";
import { Icon } from "@iconify/react";
import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  ComboBox,
  Slider,
  Switch,
} from "@min98/ui";
import { toast } from "sonner";
import { HookExclusionsModal } from "@/components/settings/HookExclusionsModal";
import { useWinTheme } from "@/lib/WinThemeProvider";
import { useWinThemeStore } from "@/stores/useWinThemeStore";
import { DockPosition, ShellSettingsDto } from "@/types/wintheme";
import { parseError } from "@/utils/systemUtil";

const DEFAULT_SHELL_SETTINGS: ShellSettingsDto = {
  glassShellEnabled: false,
  windowChromeHookEnabled: false,
  topMenubarEnabled: true,
  dockPosition: "bottom",
  dockIconSize: 46,
  dockMagnification: false,
  dockAutoHide: false,
  dockSmartHide: true,
  glassRefractionStrength: 60,
  chromeRoundedCorners: true,
  dialogThemingEnabled: true,
  gameModeAutoPause: true,
  updatedAt: "",
};

export const DeepGlassShellCard: React.FC = () => {
  const { t } = useWinTheme();
  const snapshot = useWinThemeStore((s) => s.snapshot);
  const busy = useWinThemeStore((s) => s.busy);
  const updateShellSettings = useWinThemeStore((s) => s.updateShellSettings);
  const emergencyRestoreShell = useWinThemeStore((s) => s.emergencyRestoreShell);

  const [exclusionsOpen, setExclusionsOpen] = useState(false);

  const shell = snapshot?.shellSettings ?? DEFAULT_SHELL_SETTINGS;
  const status = snapshot?.shellRuntimeStatus;
  const activeExclusionCount =
    snapshot?.hookExclusions?.filter((r) => r.enabled).length ?? 0;

  const commitShellPatch = async (patch: Partial<ShellSettingsDto>) => {
    try {
      const latest = useWinThemeStore.getState().snapshot?.shellSettings ?? DEFAULT_SHELL_SETTINGS;
      await updateShellSettings({
        ...latest,
        ...patch,
        dockIconSize: 46,
      });
      toast.success(t("shell.shellSettingsUpdatedToast"));
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleEmergencyRestore = async () => {
    try {
      await emergencyRestoreShell();
      toast.success(t("shell.emergencyRestoredToast"));
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const dockPositionOptions: Array<{ value: DockPosition; label: string }> = [
    { value: "bottom", label: t("shell.dockPosBottom") },
    { value: "left", label: t("shell.dockPosLeft") },
    { value: "right", label: t("shell.dockPosRight") },
  ];

  return (
    <>
      <Card className="border-border/80 bg-card/90">
        <CardHeader>
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div>
              <CardTitle className="flex items-center gap-2 text-base">
                <Icon icon="lucide:monitor" className="size-4 text-primary" />
                <span>{t("shell.sectionTitle")}</span>
              </CardTitle>
              <CardDescription className="mt-1 text-xs">
                {t("shell.sectionDesc")}
              </CardDescription>
            </div>
            <div className="flex flex-wrap items-center gap-1.5">
              <Badge variant={status?.shellRunning ? "default" : "secondary"}>
                {status?.shellRunning
                  ? t("shell.statusRunning")
                  : t("shell.statusStopped")}
              </Badge>
              <Badge variant="outline" className="font-mono text-[11px]">
                {t("shell.statusHooksCount", {
                  count: status?.activeHooksCount ?? 0,
                })}
              </Badge>
              <Badge variant="outline" className="text-[11px]">
                {t("shell.statusExclusionsCount", { count: activeExclusionCount })}
              </Badge>
            </div>
          </div>
        </CardHeader>

        <CardContent className="space-y-4">
          {status && (!status.shellBinaryReady || !status.hookDllsReady) && (
            <div className="flex items-start gap-2 rounded-xl border border-amber-600/45 bg-amber-500/15 p-3 text-xs font-medium text-amber-950 dark:border-amber-400/40 dark:bg-amber-500/12 dark:text-amber-100">
              <Icon
                icon="lucide:zap"
                className="mt-0.5 size-4 shrink-0 text-amber-700 dark:text-amber-300"
              />
              <div className="space-y-1">
                {!status.shellBinaryReady && <p>{t("shell.shellBinaryMissingHint")}</p>}
                {!status.hookDllsReady && <p>{t("shell.hookDllsMissingHint")}</p>}
              </div>
            </div>
          )}

          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <div className="wintheme-glass-subcard flex items-center justify-between gap-3 rounded-xl border border-border/75 bg-background/85 p-3 dark:bg-background/55">
              <div>
                <div className="text-xs font-semibold text-foreground">
                  {t("shell.glassShellLabel")}
                </div>
                <p className="mt-0.5 text-[11px] text-muted-foreground">
                  {t("shell.glassShellDesc")}
                </p>
              </div>
              <Switch
                checked={shell.glassShellEnabled}
                disabled={busy}
                onCheckedChange={(checked) =>
                  void commitShellPatch({ glassShellEnabled: checked })
                }
              />
            </div>

            <div className="wintheme-glass-subcard flex items-center justify-between gap-3 rounded-xl border border-border/75 bg-background/85 p-3 dark:bg-background/55">
              <div>
                <div className="text-xs font-semibold text-foreground">
                  {t("shell.chromeHookLabel")}
                </div>
                <p className="mt-0.5 text-[11px] text-muted-foreground">
                  {t("shell.chromeHookDesc")}
                </p>
              </div>
              <Switch
                checked={shell.windowChromeHookEnabled}
                disabled={busy}
                onCheckedChange={(checked) =>
                  void commitShellPatch({ windowChromeHookEnabled: checked })
                }
              />
            </div>

            <div className="wintheme-glass-subcard flex items-center justify-between gap-3 rounded-xl border border-border/75 bg-background/85 p-3 dark:bg-background/55">
              <div>
                <div className="text-xs font-semibold text-foreground">
                  {t("shell.topMenubarLabel")}
                </div>
                <p className="mt-0.5 text-[11px] text-muted-foreground">
                  {t("shell.topMenubarDesc")}
                </p>
              </div>
              <Switch
                checked={shell.topMenubarEnabled}
                disabled={busy}
                onCheckedChange={(checked) =>
                  void commitShellPatch({ topMenubarEnabled: checked })
                }
              />
            </div>

            <div className="wintheme-glass-subcard flex items-center justify-between gap-3 rounded-xl border border-border/75 bg-background/85 p-3 dark:bg-background/55">
              <div>
                <div className="text-xs font-semibold text-foreground">
                  {t("shell.gameModePauseLabel")}
                </div>
                <p className="mt-0.5 text-[11px] text-muted-foreground">
                  {status?.hotkeyHint ?? "Ctrl+Alt+Shift+F11"}
                </p>
              </div>
              <Switch
                checked={shell.gameModeAutoPause}
                disabled={busy}
                onCheckedChange={(checked) =>
                  void commitShellPatch({ gameModeAutoPause: checked })
                }
              />
            </div>
          </div>

          <div className="wintheme-glass-subcard grid grid-cols-1 gap-4 rounded-xl border border-border/75 bg-background/80 p-3.5 md:grid-cols-2 dark:bg-background/45">
            <div className="space-y-1.5">
              <div className="text-xs font-medium text-foreground">
                {t("shell.dockPositionLabel")}
              </div>
              <ComboBox
                options={dockPositionOptions}
                value={shell.dockPosition}
                onChange={(val) =>
                  val && void commitShellPatch({ dockPosition: val as DockPosition })
                }
                allowDeselect={false}
                className="w-full"
              />
            </div>

            <div className="space-y-2">
              <div className="flex items-center justify-between text-xs">
                <span className="font-medium text-foreground">
                  {t("shell.refractionLabel")}
                </span>
                <span className="font-mono text-muted-foreground">
                  {shell.glassRefractionStrength}%
                </span>
              </div>
              <Slider
                min={0}
                max={100}
                step={5}
                value={[shell.glassRefractionStrength]}
                disabled={busy}
                onValueChange={(vals) => {
                  const next = vals[0];
                  if (typeof next === "number") {
                    void commitShellPatch({ glassRefractionStrength: next });
                  }
                }}
              />
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-4 text-xs">
            <label className="flex items-center gap-2">
              <Switch
                checked={shell.dockMagnification}
                disabled={busy}
                onCheckedChange={(checked) =>
                  void commitShellPatch({ dockMagnification: checked })
                }
              />
              <span>{t("shell.dockMagnifyLabel")}</span>
            </label>
            <label className="flex items-center gap-2">
              <Switch
                checked={shell.dockSmartHide}
                disabled={busy}
                onCheckedChange={(checked) =>
                  void commitShellPatch({ dockSmartHide: checked })
                }
              />
              <span>{t("shell.dockSmartHideLabel")}</span>
            </label>
            <label className="flex items-center gap-2">
              <Switch
                checked={shell.chromeRoundedCorners}
                disabled={busy}
                onCheckedChange={(checked) =>
                  void commitShellPatch({ chromeRoundedCorners: checked })
                }
              />
              <span>{t("shell.chromeRoundedLabel")}</span>
            </label>
            <label className="flex items-center gap-2">
              <Switch
                checked={shell.dialogThemingEnabled}
                disabled={busy}
                onCheckedChange={(checked) =>
                  void commitShellPatch({ dialogThemingEnabled: checked })
                }
              />
              <span>{t("shell.dialogThemingLabel")}</span>
            </label>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-3">
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => setExclusionsOpen(true)}
              className="gap-1.5 rounded-xl text-xs"
            >
              <Icon icon="lucide:ban" className="size-3.5" />
              <span>
                {t("shell.manageExclusionsBtn")} ({activeExclusionCount})
              </span>
            </Button>

            <Button
              type="button"
              variant="destructive"
              size="sm"
              disabled={busy}
              onClick={() => void handleEmergencyRestore()}
              className="gap-1.5 rounded-xl text-xs"
            >
              <Icon icon="lucide:rotate-ccw" className="size-3.5" />
              <span>{t("shell.emergencyRestoreBtn")}</span>
            </Button>
          </div>
        </CardContent>
      </Card>

      <HookExclusionsModal
        open={exclusionsOpen}
        onOpenChange={setExclusionsOpen}
      />
    </>
  );
};
