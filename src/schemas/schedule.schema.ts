import { z } from "zod";

export const createAutoSwitchScheduleSchema = (
  t: (key: string, vars?: Record<string, string | number>) => string
) =>
  z.object({
    enabled: z.boolean(),
    mode: z.enum(["off", "sunset_sunrise", "custom_time"]),
    latitude: z.number().min(-90, t("label.invalidRange")).max(90, t("label.invalidRange")),
    longitude: z.number().min(-180, t("label.invalidRange")).max(180, t("label.invalidRange")),
    locationLabel: z.string().trim().min(1, t("label.required")).max(80, t("label.maxLength")),
    sunriseOffsetMin: z.number().int().min(-120, t("label.invalidRange")).max(120, t("label.invalidRange")),
    sunsetOffsetMin: z.number().int().min(-120, t("label.invalidRange")).max(120, t("label.invalidRange")),
    lightTimeHhmm: z
      .string()
      .trim()
      .regex(/^([01]\d|2[0-3]):[0-5]\d$/, t("label.invalidTime")),
    darkTimeHhmm: z
      .string()
      .trim()
      .regex(/^([01]\d|2[0-3]):[0-5]\d$/, t("label.invalidTime")),
    preferredLightThemeId: z.string().max(160, t("label.maxLength")),
    preferredDarkThemeId: z.string().max(160, t("label.maxLength")),
    pauseOnFullscreen: z.boolean(),
    darkOnBatterySaver: z.boolean(),
  });

export type AutoSwitchScheduleFormValues = z.infer<
  ReturnType<typeof createAutoSwitchScheduleSchema>
>;
