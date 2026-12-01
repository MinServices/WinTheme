"use client";

import React from "react";
import { ToasterSonner } from "@min98/ui";
import { SidebarNav } from "@/components/layout/SidebarNav";
import { TopTitleBar } from "@/components/layout/TopTitleBar";
import { useWinTheme } from "@/lib/WinThemeProvider";

interface WinThemeShellLayoutProps {
  children: React.ReactNode;
}

export const WinThemeShellLayout: React.FC<WinThemeShellLayoutProps> = ({
  children,
}) => {
  const { uiPalette, appThemeMode, uiSurfaceStyle, liquidGlassFrost, activeGlassSafeMode } =
    useWinTheme();
  const rootStyle = {
    ["--glass-frost" as string]: String(
      Math.max(0, Math.min(100, Math.round(liquidGlassFrost))) / 100
    ),
  };

  return (
    <div
      className="wintheme-shell-root wintheme-atmosphere"
      data-theme={uiPalette}
      data-app-mode={appThemeMode}
      data-surface={uiSurfaceStyle}
      data-glass-safe={activeGlassSafeMode ? "lite" : "normal"}
      style={rootStyle}
    >
      <TopTitleBar />

      <div className="flex min-h-0 flex-1 flex-col md:flex-row">
        <SidebarNav />
        <main className="min-h-0 flex-1 overflow-y-auto p-4 sm:p-6">
          {children}
        </main>
      </div>

      <ToasterSonner theme={appThemeMode} position="bottom-right" richColors />
    </div>
  );
};
