import { SupportedLocale } from "@/lib/i18n";

export function parseError(err: unknown, fallback = "Unexpected error"): string {
  if (err instanceof Error && err.message.trim()) {
    return err.message.trim();
  }
  if (typeof err === "string" && err.trim()) {
    return err.trim();
  }
  if (err && typeof err === "object" && "message" in err) {
    const msg = (err as { message?: unknown }).message;
    if (typeof msg === "string" && msg.trim()) {
      return msg.trim();
    }
  }
  return fallback;
}

export function formatTime(
  value: string | number | null | undefined,
  lang: SupportedLocale
): string {
  if (!value) {
    return "—";
  }
  const date = typeof value === "number" ? new Date(value * 1000) : new Date(value);
  if (Number.isNaN(date.getTime())) {
    return "—";
  }
  const localeTag = lang === "VI" ? "vi-VN" : "en-US";
  try {
    return new Intl.DateTimeFormat(localeTag, {
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      hour12: false,
    }).format(date);
  } catch {
    return date.toISOString().slice(0, 16).replace("T", " ");
  }
}

export function normalizeHexColor(raw: string): string {
  const clean = raw.trim();
  if (/^#[0-9A-Fa-f]{6}$/.test(clean)) {
    return clean.toUpperCase();
  }
  if (/^[0-9A-Fa-f]{6}$/.test(clean)) {
    return `#${clean.toUpperCase()}`;
  }
  return "#0078D4";
}

export function formatMinutesCountdown(
  minutes: number,
  lang: SupportedLocale
): string {
  if (!Number.isFinite(minutes) || minutes <= 0) {
    return lang === "VI" ? "< 1 phút" : "< 1m";
  }
  const hrs = Math.floor(minutes / 60);
  const mins = Math.floor(minutes % 60);
  if (hrs > 0) {
    return lang === "VI" ? `${hrs} giờ ${mins} phút` : `${hrs}h ${mins}m`;
  }
  return lang === "VI" ? `${mins} phút` : `${mins}m`;
}
