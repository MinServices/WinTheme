"use client";

import React, { useEffect, useMemo, useState } from "react";
import { useForm } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { Icon } from "@iconify/react";
import {
  Button,
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  ComboBox,
  ConfirmModal,
  Form,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  Switch,
} from "@min98/ui";
import { toast } from "sonner";
import { AppUpdaterSectionCard } from "@/components/settings/AppUpdaterSectionCard";
import { AppearanceGlassSettingsCard } from "@/components/settings/AppearanceGlassSettingsCard";
import { DeepGlassShellCard } from "@/components/settings/DeepGlassShellCard";
import { UI_PALETTES, useWinTheme } from "@/lib/WinThemeProvider";
import {
  DEFAULT_GITHUB_RELEASE_URL,
} from "@/lib/tauriBridge";
import {
  AppSettingsFormValues,
  createAppSettingsSchema,
} from "@/schemas/settings.schema";
import { useWinThemeStore } from "@/stores/useWinThemeStore";
import { AppSettingsDto } from "@/types/wintheme";
import { formatTime, parseError } from "@/utils/systemUtil";

export const TrayStartupSettingsView: React.FC = () => {
  const ctx = useWinTheme();
  const snapshot = useWinThemeStore((s) => s.snapshot);
  const busy = useWinThemeStore((s) => s.busy);
  const updateSettings = useWinThemeStore((s) => s.updateSettings);
  const captureSnapshotNow = useWinThemeStore((s) => s.captureSnapshotNow);
  const rollbackLastSnapshot = useWinThemeStore((s) => s.rollbackLastSnapshot);
  const applyLocaleStore = useWinThemeStore((s) => s.setLocaleLocal);
  const applyPaletteStore = useWinThemeStore((s) => s.setUiPaletteLocal);
  const applyAppThemeModeStore = useWinThemeStore((s) => s.setAppThemeModeLocal);
  const applySurfaceStyleStore = useWinThemeStore((s) => s.setUiSurfaceStyleLocal);
  const applyGlassFrostStore = useWinThemeStore((s) => s.setLiquidGlassFrostLocal);
  const applyAntiFreezeStore = useWinThemeStore((s) => s.setAntiFreezeGuardLocal);

  const [rollbackConfirmOpen, setRollbackConfirmOpen] = useState(false);

  const schema = useMemo(() => createAppSettingsSchema(), []);
  const settings = snapshot?.appSettings;

  const form = useForm<AppSettingsFormValues>({
    resolver: zodResolver(schema),
    defaultValues: {
      startWithWindows: false,
      startMinimizedToTray: true,
      closeToTray: true,
      language: "VI",
      uiPalette: "default",
      appThemeMode: "dark",
      uiSurfaceStyle: "solid",
      liquidGlassFrost: 52,
      antiFreezeGuard: true,
      autoCheckUpdates: true,
    },
  });

  useEffect(() => {
    if (!settings) return;
    form.reset({
      startWithWindows: settings.startWithWindows,
      startMinimizedToTray: settings.startMinimizedToTray,
      closeToTray: settings.closeToTray,
      language: settings.language,
      uiPalette: settings.uiPalette,
      appThemeMode: settings.appThemeMode ?? "dark",
      uiSurfaceStyle: settings.uiSurfaceStyle ?? "solid",
      liquidGlassFrost: settings.liquidGlassFrost ?? 52,
      antiFreezeGuard: settings.antiFreezeGuard ?? true,
      autoCheckUpdates: settings.autoCheckUpdates ?? true,
    });
  }, [settings, form]);

  if (!snapshot || !settings) return null;

  const commitAppSettingsPatch = async (patch: Partial<AppSettingsDto>) => {
    const latest = useWinThemeStore.getState().snapshot?.appSettings ?? settings;
    const next: AppSettingsDto = {
      ...latest,
      ...patch,
      updateFeedUrl: DEFAULT_GITHUB_RELEASE_URL,
    };
    try {
      if (patch.language) applyLocaleStore(patch.language);
      if (patch.uiPalette) applyPaletteStore(patch.uiPalette);
      await updateSettings(next);
      toast.success(ctx.t("message.settingsSaved"));
    } catch (err) {
      toast.error(parseError(err));
      const cur = useWinThemeStore.getState().snapshot?.appSettings;
      if (cur) {
        form.reset({
          startWithWindows: cur.startWithWindows,
          startMinimizedToTray: cur.startMinimizedToTray,
          closeToTray: cur.closeToTray,
          language: cur.language,
          uiPalette: cur.uiPalette,
          appThemeMode: cur.appThemeMode ?? "dark",
          uiSurfaceStyle: cur.uiSurfaceStyle ?? "solid",
          liquidGlassFrost: cur.liquidGlassFrost ?? 52,
          antiFreezeGuard: cur.antiFreezeGuard ?? true,
          autoCheckUpdates: cur.autoCheckUpdates ?? true,
        });
      }
    }
  };

  const handleSaveSettings = async (values: AppSettingsFormValues) => {
    const next: AppSettingsDto = {
      ...settings,
      startWithWindows: values.startWithWindows,
      startMinimizedToTray: values.startMinimizedToTray,
      closeToTray: values.closeToTray,
      language: values.language,
      uiPalette: values.uiPalette,
      appThemeMode: values.appThemeMode,
      uiSurfaceStyle: values.uiSurfaceStyle,
      liquidGlassFrost: values.liquidGlassFrost,
      antiFreezeGuard: values.antiFreezeGuard,
      autoCheckUpdates: values.autoCheckUpdates,
      updateFeedUrl: DEFAULT_GITHUB_RELEASE_URL,
    };
    try {
      applyLocaleStore(values.language);
      applyPaletteStore(values.uiPalette);
      applyAppThemeModeStore(values.appThemeMode);
      applySurfaceStyleStore(values.uiSurfaceStyle);
      applyGlassFrostStore(values.liquidGlassFrost);
      applyAntiFreezeStore(values.antiFreezeGuard);
      await updateSettings(next);
      toast.success(ctx.t("message.settingsSaved"));
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleCapture = async () => {
    try {
      await captureSnapshotNow("manual_user_backup");
      toast.success(ctx.t("message.snapshotCaptured"));
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleRollback = async () => {
    try {
      await rollbackLastSnapshot();
      setRollbackConfirmOpen(false);
      toast.success(ctx.t("message.snapshotRolledBack"));
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const languageOptions = [
    { value: "VI", label: "Tiếng Việt (VI)" },
    { value: "EN", label: "English (EN)" },
  ];

  const paletteOptions = UI_PALETTES.map((p) => ({
    value: p.id,
    label: ctx.t(p.labelKey),
  }));

  const lastSnap = snapshot.lastSnapshot;

  return (
    <div className="mx-auto flex w-full max-w-5xl flex-col gap-4">
      <h1 className="text-xl font-bold tracking-tight text-foreground">
        {ctx.t("settings.title")}
      </h1>

      <Form {...form}>
        <form
          onSubmit={(e) => void form.handleSubmit(handleSaveSettings)(e)}
          className="space-y-4"
        >
          <AppearanceGlassSettingsCard
            form={form}
            wallpaperPath={snapshot.currentAppearance.currentWallpaper}
            accentColorHex={snapshot.currentAppearance.accentColorHex}
          />

          <Card className="border-border/80 bg-card/90">
            <CardHeader>
              <CardTitle className="flex items-center gap-2 text-base">
                <Icon icon="lucide:settings" className="size-4 text-primary" />
                <span>{ctx.t("settings.startupSectionTitle")}</span>
              </CardTitle>
            </CardHeader>
            <CardContent className="space-y-3">
              <FormField
                control={form.control}
                name="startWithWindows"
                render={({ field }) => (
                  <FormItem className="flex items-center justify-between gap-3 rounded-xl border border-border/70 bg-background/55 p-3.5">
                    <FormLabel className="text-xs font-semibold">
                      {ctx.t("settings.startWithWindowsLabel")}
                    </FormLabel>
                    <FormControl>
                      <Switch
                        checked={field.value}
                        disabled={busy}
                        onCheckedChange={(checked) => {
                          field.onChange(checked);
                          void commitAppSettingsPatch({ startWithWindows: checked });
                        }}
                      />
                    </FormControl>
                  </FormItem>
                )}
              />

              <FormField
                control={form.control}
                name="startMinimizedToTray"
                render={({ field }) => (
                  <FormItem className="flex items-center justify-between gap-3 rounded-xl border border-border/70 bg-background/55 p-3.5">
                    <FormLabel className="text-xs font-semibold">
                      {ctx.t("settings.startMinimizedLabel")}
                    </FormLabel>
                    <FormControl>
                      <Switch
                        checked={field.value}
                        disabled={busy}
                        onCheckedChange={(checked) => {
                          field.onChange(checked);
                          void commitAppSettingsPatch({ startMinimizedToTray: checked });
                        }}
                      />
                    </FormControl>
                  </FormItem>
                )}
              />

              <FormField
                control={form.control}
                name="closeToTray"
                render={({ field }) => (
                  <FormItem className="flex items-center justify-between gap-3 rounded-xl border border-border/70 bg-background/55 p-3.5">
                    <FormLabel className="text-xs font-semibold">
                      {ctx.t("settings.closeToTrayLabel")}
                    </FormLabel>
                    <FormControl>
                      <Switch
                        checked={field.value}
                        disabled={busy}
                        onCheckedChange={(checked) => {
                          field.onChange(checked);
                          void commitAppSettingsPatch({ closeToTray: checked });
                        }}
                      />
                    </FormControl>
                  </FormItem>
                )}
              />

              <div className="grid grid-cols-1 gap-3 pt-1 sm:grid-cols-2">
                <FormField
                  control={form.control}
                  name="language"
                  render={({ field }) => (
                    <FormItem>
                      <FormLabel>{ctx.t("settings.languageLabel")}</FormLabel>
                      <FormControl>
                        <ComboBox
                          options={languageOptions}
                          value={field.value}
                          disabled={busy}
                          onChange={(val) => {
                            if (!val) return;
                            const lang = val as AppSettingsDto["language"];
                            field.onChange(lang);
                            void commitAppSettingsPatch({ language: lang });
                          }}
                          allowDeselect={false}
                          className="w-full"
                        />
                      </FormControl>
                    </FormItem>
                  )}
                />

                <FormField
                  control={form.control}
                  name="uiPalette"
                  render={({ field }) => (
                    <FormItem>
                      <FormLabel>{ctx.t("settings.paletteLabel")}</FormLabel>
                      <FormControl>
                        <ComboBox
                          options={paletteOptions}
                          value={field.value}
                          disabled={busy}
                          onChange={(val) => {
                            if (!val) return;
                            const pal = val as AppSettingsDto["uiPalette"];
                            field.onChange(pal);
                            void commitAppSettingsPatch({ uiPalette: pal });
                          }}
                          allowDeselect={false}
                          className="w-full"
                        />
                      </FormControl>
                    </FormItem>
                  )}
                />
              </div>

              <div className="flex justify-end pt-2">
                <Button
                  type="submit"
                  disabled={busy}
                  tooltip={ctx.t("tooltip.saveAppSettings")}
                  className="gap-1.5 rounded-xl text-xs"
                >
                  <Icon icon="lucide:check" className="size-3.5" />
                  <span>{ctx.t("settings.saveSettingsBtn")}</span>
                </Button>
              </div>
            </CardContent>
          </Card>

          <AppUpdaterSectionCard
            form={form}
            appVersion={snapshot.appVersion}
            onToggleAutoCheck={(checked) => {
              void commitAppSettingsPatch({ autoCheckUpdates: checked });
            }}
          />
        </form>
      </Form>

      <DeepGlassShellCard />

      <Card className="border-border/80 bg-card/90">
        <CardHeader>
          <CardTitle className="flex items-center gap-2 text-base">
            <Icon icon="lucide:shield-check" className="size-4 text-primary" />
            <span>{ctx.t("settings.snapshotSectionTitle")}</span>
          </CardTitle>
        </CardHeader>
        <CardContent className="space-y-3">
          {lastSnap ? (
            <div className="grid grid-cols-1 gap-2 rounded-xl border border-border/70 bg-background/60 p-3 text-xs sm:grid-cols-3">
              <div>
                <span className="text-muted-foreground">
                  {ctx.t("settings.snapshotTimeLabel")}:{" "}
                </span>
                <span className="font-mono font-semibold text-foreground">
                  {formatTime(lastSnap.createdAt, ctx.locale)}
                </span>
              </div>
              <div>
                <span className="text-muted-foreground">
                  {ctx.t("settings.snapshotReasonLabel")}:{" "}
                </span>
                <span className="font-mono text-foreground">
                  {lastSnap.reason}
                </span>
              </div>
              <div>
                <span className="text-muted-foreground">
                  {ctx.t("overview.accentColorLabel")}:{" "}
                </span>
                <span className="font-mono text-foreground">
                  {lastSnap.appearance.accentColorHex}
                </span>
              </div>
            </div>
          ) : (
            <p className="text-xs text-muted-foreground">
              {ctx.t("settings.noSnapshotText")}
            </p>
          )}

          <div className="flex flex-wrap items-center gap-2">
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={busy}
              tooltip={ctx.t("tooltip.captureSnapshot")}
              onClick={() => void handleCapture()}
              className="gap-1.5 rounded-xl text-xs"
            >
              <Icon icon="lucide:layers" className="size-3.5" />
              <span>{ctx.t("settings.captureSnapshotBtn")}</span>
            </Button>

            <Button
              type="button"
              variant="destructive"
              size="sm"
              disabled={busy || !lastSnap}
              tooltip={ctx.t("tooltip.rollbackSnapshot")}
              onClick={() => setRollbackConfirmOpen(true)}
              className="gap-1.5 rounded-xl text-xs"
            >
              <Icon icon="lucide:rotate-ccw" className="size-3.5" />
              <span>{ctx.t("settings.rollbackSnapshotBtn")}</span>
            </Button>
          </div>
        </CardContent>
      </Card>

      <ConfirmModal
        open={rollbackConfirmOpen}
        onOpenChange={setRollbackConfirmOpen}
        variant="warning"
        title={ctx.t("settings.rollbackConfirmTitle")}
        description={ctx.t("settings.rollbackConfirmDesc")}
        confirmText={ctx.t("settings.rollbackSnapshotBtn")}
        cancelText={ctx.t("editor.cancelBtn")}
        loading={busy}
        onConfirm={() => void handleRollback()}
      />
    </div>
  );
};
