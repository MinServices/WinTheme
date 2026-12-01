"use client";

import React, { useEffect, useMemo } from "react";
import { useForm } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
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
  Form,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
  Input,
  Switch,
} from "@min98/ui";
import { toast } from "sonner";
import { useWinTheme } from "@/lib/WinThemeProvider";
import {
  AutoSwitchScheduleFormValues,
  createAutoSwitchScheduleSchema,
} from "@/schemas/schedule.schema";
import { useWinThemeStore } from "@/stores/useWinThemeStore";
import { AutoSwitchConfigDto } from "@/types/wintheme";
import { formatMinutesCountdown, parseError } from "@/utils/systemUtil";

const CITY_PRESETS = [
  { label: "Ha Noi, VN", lat: 21.0285, lng: 105.8542 },
  { label: "Ho Chi Minh City, VN", lat: 10.8231, lng: 106.6297 },
  { label: "Da Nang, VN", lat: 16.0544, lng: 108.2022 },
  { label: "Tokyo, JP", lat: 35.6762, lng: 139.6503 },
  { label: "Singapore, SG", lat: 1.3521, lng: 103.8198 },
  { label: "London, UK", lat: 51.5074, lng: -0.1278 },
  { label: "New York, US", lat: 40.7128, lng: -74.006 },
];

export const AutoSwitchScheduleView: React.FC = () => {
  const { locale, t } = useWinTheme();
  const snapshot = useWinThemeStore((s) => s.snapshot);
  const busy = useWinThemeStore((s) => s.busy);
  const updateSchedule = useWinThemeStore((s) => s.updateSchedule);
  const pauseAutoSwitch = useWinThemeStore((s) => s.pauseAutoSwitch);
  const evaluateAutoSwitchNow = useWinThemeStore((s) => s.evaluateAutoSwitchNow);

  const schema = useMemo(() => createAutoSwitchScheduleSchema(t), [t]);
  const schedule = snapshot?.scheduleConfig;

  const form = useForm<AutoSwitchScheduleFormValues>({
    resolver: zodResolver(schema),
    defaultValues: {
      enabled: false,
      mode: "sunset_sunrise",
      latitude: 21.0285,
      longitude: 105.8542,
      locationLabel: "Ha Noi, VN",
      sunriseOffsetMin: 0,
      sunsetOffsetMin: 0,
      lightTimeHhmm: "06:30",
      darkTimeHhmm: "18:30",
      preferredLightThemeId: "",
      preferredDarkThemeId: "",
      pauseOnFullscreen: true,
      darkOnBatterySaver: false,
    },
  });

  useEffect(() => {
    if (!schedule) return;
    form.reset({
      enabled: schedule.enabled,
      mode: schedule.mode,
      latitude: schedule.latitude,
      longitude: schedule.longitude,
      locationLabel: schedule.locationLabel,
      sunriseOffsetMin: schedule.sunriseOffsetMin,
      sunsetOffsetMin: schedule.sunsetOffsetMin,
      lightTimeHhmm: schedule.lightTimeHhmm,
      darkTimeHhmm: schedule.darkTimeHhmm,
      preferredLightThemeId: schedule.preferredLightThemeId,
      preferredDarkThemeId: schedule.preferredDarkThemeId,
      pauseOnFullscreen: schedule.pauseOnFullscreen,
      darkOnBatterySaver: schedule.darkOnBatterySaver,
    });
  }, [schedule, form]);

  if (!snapshot || !schedule) return null;

  const watchedMode = form.watch("mode");
  const watchedEnabled = form.watch("enabled");
  const watchedLightTime = form.watch("lightTimeHhmm");
  const watchedDarkTime = form.watch("darkTimeHhmm");
  const isCustomTime = watchedMode === "custom_time";
  const isPaused = schedule.pausedUntilEpochMs > Date.now();

  const themeOptions = [
    { value: "", label: t("autoSwitch.fallbackLightMode") },
    ...snapshot.systemThemes.map((item) => ({
      value: `system:${item.id}`,
      label: `[${t("label.systemOption")}] ${item.name}`,
    })),
    ...snapshot.customThemes.map((item) => ({
      value: `custom:${item.id}`,
      label: `[${t("label.customOption")}] ${item.name}`,
    })),
  ];

  const darkThemeOptions = [
    { value: "", label: t("autoSwitch.fallbackDarkMode") },
    ...snapshot.systemThemes.map((item) => ({
      value: `system:${item.id}`,
      label: `[${t("label.systemOption")}] ${item.name}`,
    })),
    ...snapshot.customThemes.map((item) => ({
      value: `custom:${item.id}`,
      label: `[${t("label.customOption")}] ${item.name}`,
    })),
  ];

  const modeOptions = [
    { value: "sunset_sunrise", label: t("autoSwitch.modeSunsetSunrise") },
    { value: "custom_time", label: t("autoSwitch.modeCustomTime") },
    { value: "off", label: t("autoSwitch.modeOff") },
  ];

  const cityOptions = CITY_PRESETS.map((c) => ({
    value: c.label,
    label: c.label,
  }));

  const handleSubmitSchedule = async (values: AutoSwitchScheduleFormValues) => {
    const nextConfig: AutoSwitchConfigDto = {
      ...schedule,
      enabled: values.mode === "off" ? false : values.enabled,
      mode: values.mode,
      latitude: values.latitude,
      longitude: values.longitude,
      locationLabel: values.locationLabel,
      sunriseOffsetMin: values.sunriseOffsetMin,
      sunsetOffsetMin: values.sunsetOffsetMin,
      lightTimeHhmm: values.lightTimeHhmm,
      darkTimeHhmm: values.darkTimeHhmm,
      preferredLightThemeId: values.preferredLightThemeId,
      preferredDarkThemeId: values.preferredDarkThemeId,
      pauseOnFullscreen: values.pauseOnFullscreen,
      darkOnBatterySaver: values.darkOnBatterySaver,
      pausedUntilEpochMs: 0,
    };
    try {
      await updateSchedule(nextConfig);
      toast.success(t("message.scheduleSaved"));
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const triggerAutoSave = () => {
    void form.handleSubmit(handleSubmitSchedule)();
  };

  return (
    <div className="mx-auto flex w-full max-w-5xl flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-xl font-bold tracking-tight text-foreground">
          {t("autoSwitch.title")}
        </h1>

        <div className="flex flex-wrap items-center gap-2">
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={busy}
            tooltip={
              isPaused ? t("tooltip.resumeAutoSwitch") : t("tooltip.pauseAutoSwitch1h")
            }
            onClick={() =>
              void pauseAutoSwitch(isPaused ? 0 : 1)
                .then(() =>
                  toast.success(
                    isPaused ? t("message.autoResumed") : t("message.autoPaused")
                  )
                )
                .catch((err) => toast.error(parseError(err)))
            }
            className="gap-1.5 rounded-xl text-xs"
          >
            <Icon
              icon={isPaused ? "lucide:play" : "lucide:pause"}
              className="size-3.5"
            />
            <span>
              {isPaused
                ? t("autoSwitch.resumeNowBtn")
                : t("autoSwitch.pauseOneHourBtn")}
            </span>
          </Button>

          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={busy}
            tooltip={t("tooltip.evaluateNow")}
            onClick={() =>
              void evaluateAutoSwitchNow()
                .then(() => toast.success(t("message.scheduleSaved")))
                .catch((err) => toast.error(parseError(err)))
            }
            className="gap-1.5 rounded-xl text-xs"
          >
            <Icon icon="lucide:zap" className="size-3.5" />
            <span>{t("autoSwitch.runCheckNowBtn")}</span>
          </Button>
        </div>
      </div>

      {/* Active Schedule Summary Banner */}
      <Card className="border-border/80 bg-card/85">
        <CardHeader className="pb-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <CardTitle className="flex items-center gap-2 text-sm">
              <Icon
                icon={isCustomTime ? "lucide:clock" : "lucide:sunrise"}
                className={`size-4 ${isCustomTime ? "text-primary" : "text-amber-600 dark:text-amber-400"}`}
              />
              <span>
                {isCustomTime
                  ? t("autoSwitch.customScheduleCard")
                  : t("autoSwitch.solarComputedCard")}
              </span>
            </CardTitle>
            <Badge variant={watchedEnabled ? "success" : "secondary"}>
              {snapshot.solarComputation.targetPhase === "light"
                ? t("app.modeLight")
                : t("app.modeDark")}
            </Badge>
          </div>
          <CardDescription className="text-xs">
            {isCustomTime ? t("autoSwitch.modeCustomTime") : schedule.locationLabel} ·{" "}
            {isCustomTime
              ? t("overview.customLightTimeLabel")
              : t("overview.sunriseLabel")}{" "}
            <strong className="font-mono text-foreground">
              {isCustomTime
                ? watchedLightTime || snapshot.solarComputation.sunriseHhmm
                : snapshot.solarComputation.sunriseHhmm}
            </strong>{" "}
            ·{" "}
            {isCustomTime
              ? t("overview.customDarkTimeLabel")
              : t("overview.sunsetLabel")}{" "}
            <strong className="font-mono text-foreground">
              {isCustomTime
                ? watchedDarkTime || snapshot.solarComputation.sunsetHhmm
                : snapshot.solarComputation.sunsetHhmm}
            </strong>{" "}
            · {t("overview.nextSwitchLabel")}{" "}
            <strong className="font-mono text-foreground">
              {snapshot.solarComputation.nextTransitionHhmm} (
              {formatMinutesCountdown(
                snapshot.solarComputation.nextTransitionInMinutes,
                locale
              )}
              )
            </strong>
          </CardDescription>
        </CardHeader>
      </Card>

      <Form {...form}>
        <form
          onSubmit={(e) => void form.handleSubmit(handleSubmitSchedule)(e)}
          className="space-y-4"
        >
          <Card className="border-border/80 bg-card/90">
            <CardContent className="space-y-4 pt-5">
              <FormField
                control={form.control}
                name="enabled"
                render={({ field }) => (
                  <FormItem className="flex items-center justify-between gap-4 rounded-xl border border-border/70 bg-background/60 p-3.5">
                    <FormLabel className="text-sm font-semibold">
                      {t("autoSwitch.masterToggleLabel")}
                    </FormLabel>
                    <FormControl>
                      <Switch
                        checked={field.value}
                        onCheckedChange={(checked) => {
                          field.onChange(checked);
                          if (checked && form.getValues("mode") === "off") {
                            form.setValue("mode", "sunset_sunrise");
                          }
                          triggerAutoSave();
                        }}
                      />
                    </FormControl>
                  </FormItem>
                )}
              />

              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <FormField
                  control={form.control}
                  name="mode"
                  render={({ field }) => (
                    <FormItem>
                      <FormLabel>{t("autoSwitch.modeLabel")}</FormLabel>
                      <FormControl>
                        <ComboBox
                          options={modeOptions}
                          value={field.value}
                          onChange={(val) => {
                            if (!val) return;
                            field.onChange(val);
                            if (val === "off") {
                              form.setValue("enabled", false);
                            } else {
                              form.setValue("enabled", true);
                            }
                            triggerAutoSave();
                          }}
                          allowDeselect={false}
                          className="w-full"
                        />
                      </FormControl>
                      <FormMessage />
                    </FormItem>
                  )}
                />

                <FormField
                  control={form.control}
                  name="locationLabel"
                  render={({ field }) => (
                    <FormItem>
                      <FormLabel>{t("autoSwitch.cityPresetLabel")}</FormLabel>
                      <FormControl>
                        <ComboBox
                          options={cityOptions}
                          value={field.value}
                          onChange={(val) => {
                            if (!val) return;
                            field.onChange(val);
                            const preset = CITY_PRESETS.find((c) => c.label === val);
                            if (preset) {
                              form.setValue("latitude", preset.lat);
                              form.setValue("longitude", preset.lng);
                            }
                            triggerAutoSave();
                          }}
                          allowDeselect={false}
                          className="w-full"
                        />
                      </FormControl>
                      <FormMessage />
                    </FormItem>
                  )}
                />
              </div>

              {watchedMode === "sunset_sunrise" && (
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-4">
                  <FormField
                    control={form.control}
                    name="latitude"
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel>{t("autoSwitch.latitudeLabel")}</FormLabel>
                        <FormControl>
                          <Input
                            type="number"
                            step="0.0001"
                            value={field.value}
                            onChange={(e) =>
                              field.onChange(Number(e.target.value) || 0)
                            }
                            onBlur={() => {
                              field.onBlur();
                              triggerAutoSave();
                            }}
                            className="font-mono text-xs"
                          />
                        </FormControl>
                        <FormMessage />
                      </FormItem>
                    )}
                  />
                  <FormField
                    control={form.control}
                    name="longitude"
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel>{t("autoSwitch.longitudeLabel")}</FormLabel>
                        <FormControl>
                          <Input
                            type="number"
                            step="0.0001"
                            value={field.value}
                            onChange={(e) =>
                              field.onChange(Number(e.target.value) || 0)
                            }
                            onBlur={() => {
                              field.onBlur();
                              triggerAutoSave();
                            }}
                            className="font-mono text-xs"
                          />
                        </FormControl>
                        <FormMessage />
                      </FormItem>
                    )}
                  />
                  <FormField
                    control={form.control}
                    name="sunriseOffsetMin"
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel>{t("autoSwitch.sunriseOffsetLabel")}</FormLabel>
                        <FormControl>
                          <Input
                            type="number"
                            value={field.value}
                            onChange={(e) =>
                              field.onChange(Math.trunc(Number(e.target.value) || 0))
                            }
                            onBlur={() => {
                              field.onBlur();
                              triggerAutoSave();
                            }}
                            className="font-mono text-xs"
                          />
                        </FormControl>
                        <FormMessage />
                      </FormItem>
                    )}
                  />
                  <FormField
                    control={form.control}
                    name="sunsetOffsetMin"
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel>{t("autoSwitch.sunsetOffsetLabel")}</FormLabel>
                        <FormControl>
                          <Input
                            type="number"
                            value={field.value}
                            onChange={(e) =>
                              field.onChange(Math.trunc(Number(e.target.value) || 0))
                            }
                            onBlur={() => {
                              field.onBlur();
                              triggerAutoSave();
                            }}
                            className="font-mono text-xs"
                          />
                        </FormControl>
                        <FormMessage />
                      </FormItem>
                    )}
                  />
                </div>
              )}

              {watchedMode === "custom_time" && (
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <FormField
                    control={form.control}
                    name="lightTimeHhmm"
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel>{t("autoSwitch.lightTimeLabel")}</FormLabel>
                        <FormControl>
                          <Input
                            type="time"
                            className="font-mono text-xs"
                            {...field}
                            onBlur={() => {
                              field.onBlur();
                              triggerAutoSave();
                            }}
                          />
                        </FormControl>
                        <FormMessage />
                      </FormItem>
                    )}
                  />
                  <FormField
                    control={form.control}
                    name="darkTimeHhmm"
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel>{t("autoSwitch.darkTimeLabel")}</FormLabel>
                        <FormControl>
                          <Input
                            type="time"
                            className="font-mono text-xs"
                            {...field}
                            onBlur={() => {
                              field.onBlur();
                              triggerAutoSave();
                            }}
                          />
                        </FormControl>
                        <FormMessage />
                      </FormItem>
                    )}
                  />
                </div>
              )}

              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <FormField
                  control={form.control}
                  name="preferredLightThemeId"
                  render={({ field }) => (
                    <FormItem>
                      <FormLabel>{t("autoSwitch.preferredLightLabel")}</FormLabel>
                      <FormControl>
                        <ComboBox
                          options={themeOptions}
                          value={field.value}
                          onChange={(val) => {
                            field.onChange(val ?? "");
                            triggerAutoSave();
                          }}
                          allowDeselect={false}
                          className="w-full"
                        />
                      </FormControl>
                      <FormMessage />
                    </FormItem>
                  )}
                />

                <FormField
                  control={form.control}
                  name="preferredDarkThemeId"
                  render={({ field }) => (
                    <FormItem>
                      <FormLabel>{t("autoSwitch.preferredDarkLabel")}</FormLabel>
                      <FormControl>
                        <ComboBox
                          options={darkThemeOptions}
                          value={field.value}
                          onChange={(val) => {
                            field.onChange(val ?? "");
                            triggerAutoSave();
                          }}
                          allowDeselect={false}
                          className="w-full"
                        />
                      </FormControl>
                      <FormMessage />
                    </FormItem>
                  )}
                />
              </div>

              <div className="space-y-2.5 border-t border-border/70 pt-3">
                <div className="text-xs font-bold uppercase tracking-wider text-muted-foreground">
                  {t("autoSwitch.guardsTitle")}
                </div>

                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <FormField
                    control={form.control}
                    name="pauseOnFullscreen"
                    render={({ field }) => (
                      <FormItem className="flex items-center justify-between gap-3 rounded-xl border border-border/70 bg-background/55 p-3">
                        <FormLabel className="text-xs font-semibold">
                          {t("autoSwitch.pauseFullscreenLabel")}
                        </FormLabel>
                        <FormControl>
                          <Switch
                            checked={field.value}
                            onCheckedChange={(checked) => {
                              field.onChange(checked);
                              triggerAutoSave();
                            }}
                          />
                        </FormControl>
                      </FormItem>
                    )}
                  />

                  <FormField
                    control={form.control}
                    name="darkOnBatterySaver"
                    render={({ field }) => (
                      <FormItem className="flex items-center justify-between gap-3 rounded-xl border border-border/70 bg-background/55 p-3">
                        <FormLabel className="text-xs font-semibold">
                          {t("autoSwitch.batteryDarkLabel")}
                        </FormLabel>
                        <FormControl>
                          <Switch
                            checked={field.value}
                            onCheckedChange={(checked) => {
                              field.onChange(checked);
                              triggerAutoSave();
                            }}
                          />
                        </FormControl>
                      </FormItem>
                    )}
                  />
                </div>
              </div>

              <div className="flex justify-end pt-2">
                <Button
                  type="submit"
                  disabled={busy}
                  tooltip={t("tooltip.saveSchedule")}
                  className="gap-1.5 rounded-xl text-xs"
                >
                  <Icon icon="lucide:check" className="size-3.5" />
                  <span>{t("autoSwitch.saveScheduleBtn")}</span>
                </Button>
              </div>
            </CardContent>
          </Card>
        </form>
      </Form>
    </div>
  );
};
