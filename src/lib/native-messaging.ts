/** OS-specific NativeMessagingHosts example paths (fallback when detection is unavailable). */

export type OsId = "macos" | "windows" | "linux" | "unknown";

export type ExamplePath = {
  browser: string;
  path: string;
  note?: string;
};

export const OS_LABELS: Record<OsId, string> = {
  macos: "macOS",
  windows: "Windows",
  linux: "Linux",
  unknown: "Unbekanntes OS",
};

/** Mirrors `BrowserCandidate` from the Rust bridge. */
export type BrowserCandidate = {
  id: string;
  name: string;
  engine: string;
  root: string;
  hostPath: string;
  source: "well-known" | "scanned" | "custom";
  detected: boolean;
  installed: boolean;
  custom: boolean;
};

/** Static fallback examples when the OS plugin cannot be queried. */
export function examplePaths(os: OsId): ExamplePath[] {
  switch (os) {
    case "macos":
      return [
        {
          browser: "Firefox (Profil)",
          path: "~/Library/Application Support/Firefox/Profiles/<profile>/NativeMessagingHosts",
          note: "Nur wenn die globale Mozilla-Bridge nicht greift",
        },
        {
          browser: "Chrome (Profil)",
          path: "~/Library/Application Support/Google/Chrome/<profile>/NativeMessagingHosts",
          note: "Alternativ zum app-weiten Ordner",
        },
        {
          browser: "Arc / andere Chromium",
          path: "~/Library/Application Support/<BrowserName>/NativeMessagingHosts",
          note: "Ordner-Namen des Browsers einsetzen",
        },
      ];
    case "windows":
      return [
        {
          browser: "Chrome (Profil)",
          path: "%USERPROFILE%\\AppData\\Local\\Google\\Chrome\\User Data\\Default\\NativeMessagingHosts",
        },
        {
          browser: "Firefox",
          path: "%USERPROFILE%\\AppData\\Roaming\\Mozilla\\NativeMessagingHosts",
        },
        {
          browser: "Edge (Profil)",
          path: "%USERPROFILE%\\AppData\\Local\\Microsoft\\Edge\\User Data\\Default\\NativeMessagingHosts",
        },
        {
          browser: "Anderer Chromium-Browser",
          path: "%USERPROFILE%\\AppData\\Local\\<BrowserName>\\User Data\\Default\\NativeMessagingHosts",
          note: "Chrome liest auf Windows teils auch Registry-Schlüssel",
        },
      ];
    case "linux":
      return [
        {
          browser: "Chrome / Chromium",
          path: "~/.config/google-chrome/NativeMessagingHosts",
        },
        {
          browser: "Firefox",
          path: "~/.mozilla/native-messaging-hosts",
        },
        {
          browser: "Flatpak Chrome",
          path: "~/.var/app/com.google.Chrome/config/google-chrome/NativeMessagingHosts",
          note: "Sandbox-Home des Flatpak-Pakets",
        },
        {
          browser: "Anderer Browser",
          path: "~/.config/<BrowserName>/NativeMessagingHosts",
        },
      ];
    default:
      return [
        {
          browser: "Chromium-basiert",
          path: "…/<BrowserConfig>/NativeMessagingHosts",
          note: "Pfad vom Browser-Hersteller prüfen",
        },
        {
          browser: "Firefox",
          path: "…/Mozilla/native-messaging-hosts (bzw. …/NativeMessagingHosts)",
        },
      ];
  }
}

export async function detectOs(): Promise<OsId> {
  try {
    const { platform } = await import("@tauri-apps/plugin-os");
    const p = platform();
    if (p === "macos") return "macos";
    if (p === "windows") return "windows";
    if (p === "linux") return "linux";
    return "unknown";
  } catch {
    return "unknown";
  }
}
