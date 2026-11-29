import type { Metadata } from "next";
import WinThemeClient from "./wintheme-client";

export const metadata: Metadata = {
  title: "WinTheme",
  description: "Windows Built-in & Custom Theme Manager with Smart Auto-Switch",
};

export default function HomePage() {
  return <WinThemeClient />;
}
