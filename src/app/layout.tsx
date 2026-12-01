import type { Metadata } from "next";
import { WinThemeShellLayout } from "@/layouts/WinThemeShellLayout";
import { WinThemeProvider } from "@/lib/WinThemeProvider";
import "./globals.css";
import "./styles/liquid-glass.css";

export const metadata: Metadata = {
  title: "WinTheme",
  description: "Windows Built-in & Custom Theme Manager with Smart Auto-Switch",
};

export default function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  return (
    <html lang="vi" className="dark antialiased" suppressHydrationWarning>
      <body>
        <WinThemeProvider>
          <WinThemeShellLayout>{children}</WinThemeShellLayout>
        </WinThemeProvider>
      </body>
    </html>
  );
}
