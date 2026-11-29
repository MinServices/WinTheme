import { z } from "zod";

export const createAppSettingsSchema = () =>
  z.object({
    startWithWindows: z.boolean(),
    startMinimizedToTray: z.boolean(),
    closeToTray: z.boolean(),
    language: z.enum(["EN", "VI"]),
    uiPalette: z.enum(["default", "ocean", "emerald", "amber", "violet"]),
    appThemeMode: z.enum(["light", "dark"]),
    autoCheckUpdates: z.boolean(),
  });

export type AppSettingsFormValues = z.infer<
  ReturnType<typeof createAppSettingsSchema>
>;
