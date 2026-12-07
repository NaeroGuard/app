/** Shared app state across SvelteKit routes (Svelte 5 runes). */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import Database from "@tauri-apps/plugin-sql";

export type Stats = {
  dnsRules: number;
  browserRules: number;
  skipped: number;
  safariWritten: number;
  safariSkipped: number;
  dnrWritten: number;
  dnrSkipped: number;
  dnrRulesets: number;
  firefoxDomains: number;
  firefoxUrlRules: number;
};

export type CompileOutcome = { stats: Stats; outputDir: string };

/** Default filter lists, seeded on first launch (EasyList + EasyPrivacy). */
export const DEFAULT_SUBSCRIPTIONS = [
  "https://easylist.to/easylist/easylist.txt",
  "https://easylist.to/easylist/easyprivacy.txt",
];

export type Sub = { url: string; enabled: boolean };

export type LogEntry = {
  time: string;
  domain: string;
  blocked: boolean;
  by: string | null;
};

export const DB_PATH = "sqlite:naeroguard.db";
export const MAX_LOG = 50;

function lines(text: string): string[] {
  return text
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l.length > 0);
}

function toException(line: string): string {
  if (line.startsWith("@@")) return line;
  const bare = line.replace(/^\|\|/, "").replace(/\^$/, "");
  return `@@||${bare}^`;
}

class AppStore {
  subs = $state<Sub[]>([]);
  newUrl = $state("");
  blockRules = $state("");
  whitelist = $state("");
  db = $state<Database | null>(null);
  storageError = $state<string | null>(null);

  compiling = $state(false);
  compileError = $state<string | null>(null);
  outcome = $state<CompileOutcome | null>(null);
  compiledAt = $state<string | null>(null);

  domain = $state("");
  probing = $state(false);
  probeError = $state<string | null>(null);
  log = $state<LogEntry[]>([]);

  enabledCount = $derived(this.subs.filter((s) => s.enabled).length);
  totalRules = $derived(
    this.outcome ? this.outcome.stats.dnsRules + this.outcome.stats.browserRules : null,
  );

  private loaded = false;
  private unlisten: Promise<() => void> | null = null;

  async init(): Promise<void> {
    if (this.loaded) return;
    this.loaded = true;
    try {
      const conn = await Database.load(DB_PATH);
      this.db = conn;
      const subRows = await conn.select<Array<{ url: string; enabled: number }>>(
        "SELECT url, enabled FROM subscriptions ORDER BY rowid",
      );
      const blockRows = await conn.select<Array<{ rule: string }>>(
        "SELECT rule FROM custom_rules ORDER BY rowid",
      );
      const whiteRows = await conn.select<Array<{ rule: string }>>(
        "SELECT rule FROM whitelist_rules ORDER BY rowid",
      );
      this.subs = subRows.map((r) => ({ url: r.url, enabled: r.enabled === 1 }));
      // First launch: seed the default lists (EasyList + EasyPrivacy).
      if (this.subs.length === 0) {
        this.subs = DEFAULT_SUBSCRIPTIONS.map((url) => ({ url, enabled: true }));
        await this.persistSubs().catch(() => {});
      }
      this.blockRules = blockRows.map((r) => r.rule).join("\n");
      try {
        const bridged = await invoke<string[]>("get_whitelist");
        this.whitelist =
          bridged.length > 0 ? bridged.join("\n") : whiteRows.map((r) => r.rule).join("\n");
      } catch {
        this.whitelist = whiteRows.map((r) => r.rule).join("\n");
      }
    } catch (e) {
      this.storageError = String(e);
    }

    this.unlisten = listen<string[]>("whitelist-changed", (ev) => {
      const next = ev.payload.join("\n");
      if (next !== this.whitelist) {
        this.whitelist = next;
        void this.persistRules().catch(() => {});
      }
    });
  }

  async persistSubs(): Promise<void> {
    if (!this.db) throw new Error("Datenbank nicht bereit");
    await this.db.execute("DELETE FROM subscriptions");
    for (const s of this.subs) {
      await this.db.execute("INSERT INTO subscriptions (url, enabled) VALUES ($1, $2)", [
        s.url,
        s.enabled ? 1 : 0,
      ]);
    }
  }

  async persistRules(): Promise<void> {
    if (!this.db) throw new Error("Datenbank nicht bereit");
    await this.db.execute("DELETE FROM custom_rules");
    for (const l of lines(this.blockRules)) {
      await this.db.execute("INSERT INTO custom_rules (rule) VALUES ($1)", [l]);
    }
    await this.db.execute("DELETE FROM whitelist_rules");
    const white = lines(this.whitelist);
    for (const l of white) {
      await this.db.execute("INSERT INTO whitelist_rules (rule) VALUES ($1)", [l]);
    }
    try {
      await invoke<string[]>("set_whitelist", { domains: white });
    } catch {
      // Bridge optional — SQLite remains the local fallback.
    }
  }

  async saveSubs(): Promise<void> {
    try {
      await this.persistSubs();
      this.storageError = null;
    } catch (e) {
      this.storageError = String(e);
    }
  }

  async saveRules(): Promise<void> {
    try {
      await this.persistRules();
      this.storageError = null;
    } catch (e) {
      this.storageError = String(e);
    }
  }

  async saveAll(): Promise<void> {
    await this.persistSubs();
    await this.persistRules();
    this.storageError = null;
  }

  addUrl(): void {
    const v = this.newUrl.trim();
    if (!v || this.subs.some((s) => s.url === v)) return;
    this.subs = [...this.subs, { url: v, enabled: true }];
    this.newUrl = "";
    void this.saveSubs();
  }

  removeUrl(url: string): void {
    this.subs = this.subs.filter((s) => s.url !== url);
    void this.saveSubs();
  }

  toggleUrl(url: string): void {
    this.subs = this.subs.map((s) => (s.url === url ? { ...s, enabled: !s.enabled } : s));
    void this.saveSubs();
  }

  setAll(enabled: boolean): void {
    this.subs = this.subs.map((s) => ({ ...s, enabled }));
    void this.saveSubs();
  }

  async compile(): Promise<void> {
    if (this.compiling) return;
    this.compiling = true;
    this.compileError = null;
    try {
      await this.saveAll();
      const enabledUrls = this.subs.filter((s) => s.enabled).map((s) => s.url);
      const customRules = [...lines(this.blockRules), ...lines(this.whitelist).map(toException)];
      this.outcome = await invoke<CompileOutcome>("update_filters", {
        urls: enabledUrls,
        customRules,
      });
      this.compiledAt = new Date().toLocaleTimeString();
    } catch (e) {
      this.compileError = String(e);
      this.outcome = null;
      this.compiledAt = null;
    } finally {
      this.compiling = false;
    }
  }

  async probe(): Promise<void> {
    const d = this.domain.trim();
    if (!d || this.probing) return;
    this.probing = true;
    this.probeError = null;
    try {
      const matched = await invoke<string | null>("check_domain", { domain: d });
      const entry: LogEntry = {
        time: new Date().toLocaleTimeString(),
        domain: d,
        blocked: matched !== null,
        by: matched,
      };
      this.log = [entry, ...this.log].slice(0, MAX_LOG);
    } catch (e) {
      this.probeError = String(e);
    } finally {
      this.probing = false;
    }
  }

  clearLog(): void {
    this.log = [];
  }
}

export const appStore = new AppStore();
export { lines };
