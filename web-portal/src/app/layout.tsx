import type { Metadata } from "next";
import "./globals.css";

export const metadata: Metadata = {
  title: "Unified Search Engine — Web & Team Portal",
  description:
    "Next.js Web & Team Portal for the Unified Search Engine for Distributed AEC-O Project Files (TUM Software Lab 2026).",
};

export default function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  return (
    <html lang="en" className="dark">
      <body className="min-h-screen antialiased selection:bg-indigo-500/30 selection:text-indigo-200">
        {children}
      </body>
    </html>
  );
}
