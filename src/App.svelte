<script lang="ts">
  import "./app.css";
  import { invoke } from "@tauri-apps/api/core";
  import Database from "@tauri-apps/plugin-sql";

  type Stats = {
    dnsRules: number;
    browserRules: number;
    skipped: number;
    safariWritten: number;
    safariSkipped: number;
  };

  type CompileOutcome = { stats: Stats; outputDir: string };

  type View = "dashboard" | "lists" | "rules" | "log";

  type Sub = { url: string; enabled: boolean };

  type LogEntry = {
    time: string;
    domain: string;
    blocked: boolean;
    by: string | null;
  };

  const DB_PATH = "sqlite:naeroguard.db";
  const MAX_LOG = 50;

  let view = $state<View>("dashboard");
  let subs = $state<Sub[]>([]);
  let newUrl = $state("");
  let blockRules = $state("");
  let whitelist = $state("");
  let db = $state<Database | null>(null);
  let storageError = $state<string | null>(null);

  let compiling = $state(false);
  let compileError = $state<string | null>(null);
  let outcome = $state<CompileOutcome | null>(null);
  let compiledAt = $state<string | null>(null);

  let domain = $state("");
  let probing = $state(false);
  let probeError = $state<string | null>(null);
  let log = $state<LogEntry[]>([]);

  const enabledCount = $derived(subs.filter((s) => s.enabled).length);
  const totalRules = $derived(outcome ? outcome.stats.dnsRules + outcome.stats.browserRules : null);

  $effect(() => {
    void (async () => {
      try {
        const conn = await Database.load(DB_PATH);
        const subRows = await conn.select<Array<{ url: string; enabled: number }>>("SELECT url, enabled FROM subscriptions ORDER BY rowid");
        const blockRows = await conn.select<Array<{ rule: string }>>("SELECT rule FROM custom_rules ORDER BY rowid");
        const whiteRows = await conn.select<Array<{ rule: string }>>("SELECT rule FROM whitelist_rules ORDER BY rowid");
        subs = subRows.map((r) => ({ url: r.url, enabled: r.enabled === 1 }));
        blockRules = blockRows.map((r) => r.rule).join("\n");
        whitelist = whiteRows.map((r) => r.rule).join("\n");
        db = conn;
      } catch (e) {
        storageError = String(e);
      }
    })();
  });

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

  async function persistSubs() {
    if (!db) throw new Error("Datenbank nicht bereit");
    await db.execute("DELETE FROM subscriptions");
    for (const s of subs) {
      await db.execute("INSERT INTO subscriptions (url, enabled) VALUES ($1, $2)", [s.url, s.enabled ? 1 : 0]);
    }
  }

  async function persistRules() {
    if (!db) throw new Error("Datenbank nicht bereit");
    await db.execute("DELETE FROM custom_rules");
    for (const l of lines(blockRules)) {
      await db.execute("INSERT INTO custom_rules (rule) VALUES ($1)", [l]);
    }
    await db.execute("DELETE FROM whitelist_rules");
    for (const l of lines(whitelist)) {
      await db.execute("INSERT INTO whitelist_rules (rule) VALUES ($1)", [l]);
    }
  }

  async function saveSubs() {
    try {
      await persistSubs();
      storageError = null;
    } catch (e) {
      storageError = String(e);
    }
  }

  async function saveRules() {
    try {
      await persistRules();
      storageError = null;
    } catch (e) {
      storageError = String(e);
    }
  }

  async function saveAll() {
    try {
      await persistSubs();
      await persistRules();
      storageError = null;
    } catch (e) {
      storageError = String(e);
      throw e;
    }
  }

  function addUrl() {
    const v = newUrl.trim();
    if (!v || subs.some((s) => s.url === v)) return;
    subs = [...subs, { url: v, enabled: true }];
    newUrl = "";
    void saveSubs();
  }

  function removeUrl(url: string) {
    subs = subs.filter((s) => s.url !== url);
    void saveSubs();
  }

  function toggleUrl(url: string) {
    subs = subs.map((s) => (s.url === url ? { ...s, enabled: !s.enabled } : s));
    void saveSubs();
  }

  function setAll(enabled: boolean) {
    subs = subs.map((s) => ({ ...s, enabled }));
    void saveSubs();
  }

  async function compile() {
    if (compiling) return;
    compiling = true;
    compileError = null;
    try {
      await saveAll();
      const enabledUrls = subs.filter((s) => s.enabled).map((s) => s.url);
      const customRules = [...lines(blockRules), ...lines(whitelist).map(toException)];
      outcome = await invoke<CompileOutcome>("update_filters", {
        urls: enabledUrls,
        customRules,
      });
      compiledAt = new Date().toLocaleTimeString();
    } catch (e) {
      compileError = String(e);
      outcome = null;
      compiledAt = null;
    } finally {
      compiling = false;
    }
  }

  async function probe() {
    const d = domain.trim();
    if (!d || probing) return;
    probing = true;
    probeError = null;
    try {
      const matched = await invoke<string | null>("check_domain", {
        domain: d,
      });
      const entry: LogEntry = {
        time: new Date().toLocaleTimeString(),
        domain: d,
        blocked: matched !== null,
        by: matched,
      };
      log = [entry, ...log].slice(0, MAX_LOG);
    } catch (e) {
      probeError = String(e);
    } finally {
      probing = false;
    }
  }
</script>

<div class="shell">
  <aside class="sidebar">
    <div class="brand">
      <span class="logo">NG</span>
      <span class="brand-name">NaeroGuard</span>
    </div>

    <nav class="nav">
      <button type="button" class="nav-item" class:active={view === "dashboard"} onclick={() => (view = "dashboard")}>
        <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M4 14a8 8 0 0 1 16 0" />
          <path d="M12 14l3.5-4" />
          <circle cx="12" cy="14" r="1.4" fill="currentColor" stroke="none" />
        </svg>
        <span>Dashboard</span>
      </button>

      <button type="button" class="nav-item" class:active={view === "lists"} onclick={() => (view = "lists")}>
        <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M5 5h14l-5.5 6.5V18L8.5 16.5v-5z" />
        </svg>
        <span>Filterlisten</span>
        <span class="nav-count">{enabledCount}/{subs.length}</span>
      </button>

      <button type="button" class="nav-item" class:active={view === "rules"} onclick={() => (view = "rules")}>
        <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M7 4h7l4 4v12H7z" />
          <path d="M14 4v4h4" />
          <path d="M10 12h5M10 15h5" />
        </svg>
        <span>Eigene Regeln</span>
      </button>

      <button type="button" class="nav-item" class:active={view === "log"} onclick={() => (view = "log")}>
        <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <circle cx="12" cy="12" r="7.5" />
          <path d="M12 8.5V12l2.5 1.5" />
        </svg>
        <span>Abfrageprotokoll</span>
        {#if log.length > 0}
          <span class="nav-count">{log.length}</span>
        {/if}
      </button>
    </nav>

    <div class="sidebar-foot">
      {#if outcome}
        <span class="pill ready">● {totalRules} Regeln aktiv</span>
      {:else}
        <span class="pill idle">○ Noch nicht kompiliert</span>
      {/if}
    </div>
  </aside>

  <main class="content">
    {#if view === "dashboard"}
      <div class="view-head">
        <h1>Dashboard</h1>
        {#if outcome}
          <span class="pill ready">Kompiliert ✓</span>
        {:else}
          <span class="pill idle">Inaktiv</span>
        {/if}
      </div>

      <div class="cards">
        <div class="stat">
          <div class="stat-label">DNS-Regeln</div>
          <div class="stat-value" class:empty={!outcome}>
            {outcome?.stats.dnsRules ?? "—"}
          </div>
        </div>
        <div class="stat">
          <div class="stat-label">Browser-Regeln</div>
          <div class="stat-value" class:empty={!outcome}>
            {outcome?.stats.browserRules ?? "—"}
          </div>
        </div>
        <div class="stat">
          <div class="stat-label">Safari-Regeln</div>
          <div class="stat-value" class:empty={!outcome}>
            {outcome?.stats.safariWritten ?? "—"}
          </div>
        </div>
        <div class="stat">
          <div class="stat-label">Übersprungen</div>
          <div class="stat-value" class:empty={!outcome}>
            {outcome?.stats.skipped ?? "—"}
          </div>
        </div>
      </div>

      <div class="panel">
        <div class="panel-head">
          <h2>Kompilierung</h2>
          <span class="muted small">
            {#if compiledAt}
              Zuletzt: {compiledAt}
            {/if}
          </span>
        </div>
        {#if storageError}
          <div class="error">{storageError}</div>
        {/if}
        {#if compileError}
          <div class="error">{compileError}</div>
        {/if}
        <div class="compile-row">
          <div class="output">
            <div class="muted small">Ausgabe-Verzeichnis</div>
            <code>{outcome?.outputDir ?? "—"}</code>
          </div>
          <button type="button" class="btn btn-primary" disabled={compiling || enabledCount === 0} onclick={compile}>
            {compiling ? "Kompiliere …" : "Kompilieren"}
          </button>
        </div>
        <div class="muted small">
          {#if subs.length === 0}
            Keine Filterlisten vorhanden –
            <button type="button" class="link" onclick={() => (view = "lists")}> Liste hinzufügen </button>
          {:else}
            {enabledCount} von {subs.length} Listen aktiv
          {/if}
        </div>
      </div>
    {:else if view === "lists"}
      <div class="view-head">
        <h1>Filterlisten</h1>
        <span class="muted small">{enabledCount} von {subs.length} aktiv</span>
      </div>

      <div class="panel">
        {#if storageError}
          <div class="error">{storageError}</div>
        {/if}
        <div class="addrow">
          <input type="text" bind:value={newUrl} placeholder="https://example.com/filterlist.txt" onkeydown={(e) => e.key === "Enter" && addUrl()} />
          <button type="button" class="btn btn-primary" onclick={addUrl}> Hinzufügen </button>
        </div>

        {#if subs.length === 0}
          <p class="empty">Noch keine Filterlisten. Füge eine URL oben hinzu – z.&nbsp;B. eine EasyList- oder EasyPrivacy-Liste.</p>
        {:else}
          <div class="panel-head sub">
            <span class="muted small">Aktiv-Status wirkt bei der nächsten Kompilierung</span>
            <span class="btn-group">
              <button type="button" class="btn btn-ghost" onclick={() => setAll(true)}> Alle an </button>
              <button type="button" class="btn btn-ghost" onclick={() => setAll(false)}> Alle aus </button>
            </span>
          </div>
          <div class="list">
            {#each subs as s, i (s.url)}
              <div class="list-row" class:off={!s.enabled}>
                <button type="button" class="switch" class:on={s.enabled} role="switch" aria-checked={s.enabled} aria-label="Liste aktiv" onclick={() => toggleUrl(s.url)}>
                  <span class="knob"></span>
                </button>
                <span class="idx">{i + 1}</span>
                <span class="url">{s.url}</span>
                <button type="button" class="icon-btn" title="Entfernen" aria-label="Liste entfernen" onclick={() => removeUrl(s.url)}> ✕ </button>
              </div>
            {/each}
          </div>
        {/if}
      </div>

      <div class="panel actions">
        <button type="button" class="btn btn-primary" disabled={compiling || enabledCount === 0} onclick={compile}>
          {compiling ? "Kompiliere …" : "Kompilieren"}
        </button>
        <span class="muted small"> Speichert die Listen und schreibt die Blocklisten-Dateien. </span>
      </div>
    {:else if view === "rules"}
      <div class="view-head">
        <h1>Eigene Regeln</h1>
        <span class="muted small">Speichern beim Verlassen des Feldes</span>
      </div>

      <div class="panel">
        <div class="panel-head">
          <h2>Blockierregeln</h2>
          <span class="muted small">{lines(blockRules).length} Regeln</span>
        </div>
        {#if storageError}
          <div class="error">{storageError}</div>
        {/if}
        <p class="muted small">
          Eine Regel pro Zeile, z.&nbsp;B. <code>||ads.example.com^</code> für DNS-Blockregeln oder <code>example.com##.banner</code> für Browser-Regeln.
        </p>
        <textarea bind:value={blockRules} rows="10" spellcheck="false" placeholder={"||ads.example.com^\n||tracker.example.org^"} onchange={() => saveRules()}></textarea>
      </div>

      <div class="panel">
        <div class="panel-head">
          <h2>Whitelist</h2>
          <span class="muted small">{lines(whitelist).length} Domänen</span>
        </div>
        <p class="muted small">
          Zugelassene Domänen, eine pro Zeile. Diese gewinnen immer gegenüber Blockregeln (Ausnahme, <code>@@</code>-Regel).
        </p>
        <textarea bind:value={whitelist} rows="6" spellcheck="false" placeholder={"good.example.com\ncdn.example.org"} onchange={() => saveRules()}></textarea>
      </div>
    {:else}
      <div class="view-head">
        <h1>Abfrageprotokoll</h1>
        <span class="muted small">{log.length} Einträge</span>
      </div>

      <div class="panel">
        <div class="addrow">
          <input type="text" bind:value={domain} placeholder="domain.example.com" onkeydown={(e) => e.key === "Enter" && probe()} />
          <button type="button" class="btn btn-primary" disabled={probing || domain.trim().length === 0} onclick={probe}>
            {probing ? "Prüfe …" : "Prüfen"}
          </button>
        </div>
        {#if probeError}
          <div class="error">{probeError}</div>
        {/if}

        {#if log.length === 0}
          <p class="empty">Noch keine Abfragen. Prüfe oben eine Domäne gegen die kompilierte Blocklist.</p>
        {:else}
          <div class="panel-head sub">
            <span class="muted small">Neueste zuerst · max. {MAX_LOG} Einträge</span>
            <button type="button" class="btn btn-ghost" onclick={() => (log = [])}> Protokoll leeren </button>
          </div>
          <div class="log-table">
            <div class="log-row head">
              <span>Zeit</span>
              <span>Domäne</span>
              <span>Ergebnis</span>
              <span>Regel</span>
            </div>
            {#each log as e (e.time + e.domain)}
              <div class="log-row">
                <span class="mono">{e.time}</span>
                <span class="mono ellipsis">{e.domain}</span>
                <span>
                  <span class="badge" class:blocked={e.blocked} class:allowed={!e.blocked}>
                    {e.blocked ? "Blockiert" : "Erlaubt"}
                  </span>
                </span>
                <span class="mono muted ellipsis" title={e.by ?? ""}>
                  {e.by ?? "—"}
                </span>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  </main>
</div>

<style>
</style>
