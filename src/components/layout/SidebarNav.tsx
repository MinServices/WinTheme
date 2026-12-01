"use client";

import React from "react";
import { Icon } from "@iconify/react";
import { Badge } from "@min98/ui";
import { AppTooltip } from "@/components/layout/AppTooltip";
import { useWinTheme } from "@/lib/WinThemeProvider";
import { useWinThemeStore } from "@/stores/useWinThemeStore";
import { WinThemeNavTab } from "@/types/wintheme";
import { formatMinutesCountdown } from "@/utils/systemUtil";

interface NavItemConfig {
  id: WinThemeNavTab;
  icon: string;
  labelKey: string;
}

const NAV_ITEMS: NavItemConfig[] = [
  { id: "overview", icon: "lucide:layout-dashboard", labelKey: "nav.overview" },
  { id: "system-themes", icon: "lucide:monitor", labelKey: "nav.systemThemes" },
  { id: "custom-themes", icon: "lucide:palette", labelKey: "nav.customThemes" },
  { id: "auto-switch", icon: "lucide:sunrise", labelKey: "nav.autoSwitch" },
  { id: "settings", icon: "lucide:settings", labelKey: "nav.settings" },
];

export const SidebarNav: React.FC = () => {
  const { locale, t } = useWinTheme();
  const activeTab = useWinThemeStore((s) => s.activeTab);
  const setActiveTab = useWinThemeStore((s) => s.setActiveTab);
  const snapshot = useWinThemeStore((s) => s.snapshot);

  const systemCount = snapshot?.systemThemes.length ?? 0;
  const customCount = snapshot?.customThemes.length ?? 0;
  const autoEnabled = snapshot?.scheduleConfig.enabled ?? false;
  const isCustomTime = snapshot?.scheduleConfig.mode === "custom_time";
  const solar = snapshot?.solarComputation;

  const badgeByTab = (id: WinThemeNavTab): string | null => {
    if (id === "system-themes") return String(systemCount);
    if (id === "custom-themes") return String(customCount);
    if (id === "auto-switch") {
      return autoEnabled ? t("status.active") : t("status.disabled");
    }
    return null;
  };

  return (
    <aside className="wintheme-glass-sidebar flex w-full shrink-0 flex-col justify-between gap-3 border-b border-border/80 bg-card/60 p-3 md:w-64 md:border-r md:border-b-0">
      <div className="flex flex-col gap-1.5">
        <div className="px-2 pb-1 pt-0.5 text-[11px] font-bold uppercase tracking-wider text-muted-foreground">
          {t("nav.heading")}
        </div>

        <nav
          aria-label={t("nav.heading")}
          className="grid grid-cols-2 gap-1.5 sm:grid-cols-3 md:grid-cols-1"
        >
          {NAV_ITEMS.map((item) => {
            const selected = activeTab === item.id;
            const badge = badgeByTab(item.id);
            return (
              <AppTooltip
                key={item.id}
                side="right"
                delayDuration={200}
                content={t(item.labelKey)}
              >
                <button
                  type="button"
                  onClick={() => setActiveTab(item.id)}
                  className={`wintheme-glass-nav-pill flex w-full items-center justify-between gap-2 rounded-xl border px-3 py-2.5 text-left transition-colors ${
                    selected
                      ? "is-selected border-primary/45 bg-primary/10 text-foreground shadow-[var(--shadow-soft-xs)]"
                      : "border-transparent bg-transparent text-muted-foreground hover:border-border/70 hover:bg-background/50 hover:text-foreground"
                  }`}
                >
                  <div className="flex min-w-0 items-center gap-2.5">
                    <Icon
                      icon={item.icon}
                      className={`size-4 shrink-0 ${
                        selected ? "text-primary" : "text-muted-foreground"
                      }`}
                    />
                    <span className="truncate text-xs font-semibold">
                      {t(item.labelKey)}
                    </span>
                  </div>
                  {badge && (
                    <Badge
                      variant={
                        item.id === "auto-switch"
                          ? autoEnabled
                            ? "success"
                            : "secondary"
                          : "outline"
                      }
                      className="shrink-0 px-1.5 py-0 font-mono text-[10px]"
                    >
                      {badge}
                    </Badge>
                  )}
                </button>
              </AppTooltip>
            );
          })}
        </nav>
      </div>

      {solar && (
        <div className="wintheme-glass-subcard hidden rounded-xl border border-border/80 bg-background/60 p-3 md:block">
          <div className="flex items-center justify-between text-[11px] font-semibold text-foreground">
            <span className="flex items-center gap-1.5">
              <Icon icon="lucide:clock" className="size-3.5 text-primary" />
              <span>{t("overview.solarTimelineTitle")}</span>
            </span>
          </div>
          <div className="mt-2 grid grid-cols-2 gap-2 text-[11px]">
            <div className="rounded-lg border border-border/60 bg-card/70 px-2 py-1.5">
              <div className="flex items-center gap-1 text-muted-foreground">
                <Icon
                  icon={isCustomTime ? "lucide:sun" : "lucide:sunrise"}
                  className="size-3 shrink-0 text-amber-600 dark:text-amber-400"
                />
                <span className="truncate">
                  {isCustomTime
                    ? t("overview.customLightTimeLabel")
                    : t("overview.sunriseLabel")}
                </span>
              </div>
              <div className="mt-0.5 font-mono font-bold text-foreground">
                {solar.sunriseHhmm}
              </div>
            </div>
            <div className="rounded-lg border border-border/60 bg-card/70 px-2 py-1.5">
              <div className="flex items-center gap-1 text-muted-foreground">
                <Icon
                  icon={isCustomTime ? "lucide:moon" : "lucide:sunset"}
                  className="size-3 shrink-0 text-indigo-600 dark:text-indigo-400"
                />
                <span className="truncate">
                  {isCustomTime
                    ? t("overview.customDarkTimeLabel")
                    : t("overview.sunsetLabel")}
                </span>
              </div>
              <div className="mt-0.5 font-mono font-bold text-foreground">
                {solar.sunsetHhmm}
              </div>
            </div>
          </div>
          <div className="mt-2 flex items-center justify-between border-t border-border/60 pt-2 text-[10.5px] text-muted-foreground">
            <span>{t("overview.nextSwitchLabel")}</span>
            <span className="font-mono font-semibold text-foreground">
              {solar.nextTransitionHhmm} (
              {formatMinutesCountdown(solar.nextTransitionInMinutes, locale)})
            </span>
          </div>
        </div>
      )}
    </aside>
  );
};
