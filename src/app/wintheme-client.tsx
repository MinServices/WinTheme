"use client";

import React from "react";
import { OverviewDashboardView } from "@/components/overview/OverviewDashboardView";
import { AutoSwitchScheduleView } from "@/components/schedule/AutoSwitchScheduleView";
import { TrayStartupSettingsView } from "@/components/settings/TrayStartupSettingsView";
import { CustomThemesView } from "@/components/themes/CustomThemesView";
import { SystemThemesView } from "@/components/themes/SystemThemesView";
import { useWinThemeStore } from "@/stores/useWinThemeStore";

export default function WinThemeClient() {
  const activeTab = useWinThemeStore((s) => s.activeTab);

  return (
    <div className="w-full pb-4">
      {activeTab === "overview" && <OverviewDashboardView />}
      {activeTab === "system-themes" && <SystemThemesView />}
      {activeTab === "custom-themes" && <CustomThemesView />}
      {activeTab === "auto-switch" && <AutoSwitchScheduleView />}
      {activeTab === "settings" && <TrayStartupSettingsView />}
    </div>
  );
}
