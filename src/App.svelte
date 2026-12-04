<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import Database from "@tauri-apps/plugin-sql";
  import * as Alert from "$lib/components/ui/alert";
  import * as Card from "$lib/components/ui/card";
  import * as Empty from "$lib/components/ui/empty";
  import * as Sidebar from "$lib/components/ui/sidebar";
  import * as Table from "$lib/components/ui/table";
  import { Badge } from "$lib/components/ui/badge";
  import { Button } from "$lib/components/ui/button";
  import { Input } from "$lib/components/ui/input";
  import { Spinner } from "$lib/components/ui/spinner";
  import { Switch } from "$lib/components/ui/switch";
  import { Textarea } from "$lib/components/ui/textarea";
  import FilterIcon from "@lucide/svelte/icons/filter";
  import HistoryIcon from "@lucide/svelte/icons/history";
  import LayoutDashboardIcon from "@lucide/svelte/icons/layout-dashboard";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import ScrollTextIcon from "@lucide/svelte/icons/scroll-text";
  import XIcon from "@lucide/svelte/icons/x";
  import { ModeWatcher } from "mode-watcher";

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

  const navItems = [
    { id: "dashboard", label: "Dashboard", icon: LayoutDashboardIcon },
    { id: "lists", label: "Filterlisten", icon: FilterIcon },
    { id: "rules", label: "Eigene Regeln", icon: ScrollTextIcon },
    { id: "log", label: "Abfrageprotokoll", icon: HistoryIcon },
  ] as const satisfies ReadonlyArray<{ id: View; label: string; icon: unknown }>;

  const viewTitles: Record<View, string> = {
    dashboard: "Dashboard",
    lists: "Filterlisten",
    rules: "Eigene Regeln",
    log: "Abfrageprotokoll",
  };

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

<svelte:head>
  <title>NaeroGuard</title>
</svelte:head>

<ModeWatcher defaultMode="system" />

<Sidebar.Provider>
  <Sidebar.Root collapsible="icon">
    <Sidebar.Header>
      <div class="flex h-9 items-center gap-2 px-3 group-data-[collapsible=icon]:justify-center group-data-[collapsible=icon]:px-0">
        <span class="flex size-8 shrink-0 items-center justify-center rounded-xl bg-primary text-[10px] font-bold text-primary-foreground">NG</span>
        <span class="truncate text-sm font-semibold group-data-[collapsible=icon]:hidden">NaeroGuard</span>
      </div>
    </Sidebar.Header>

    <Sidebar.Content>
      <Sidebar.Group>
        <Sidebar.GroupLabel>Navigation</Sidebar.GroupLabel>
        <Sidebar.Menu>
          {#each navItems as item (item.id)}
            {@const Icon = item.icon}
            <Sidebar.MenuItem>
              <Sidebar.MenuButton isActive={view === item.id} tooltipContent={item.label} onclick={() => (view = item.id)}>
                <Icon />
                <span>{item.label}</span>
              </Sidebar.MenuButton>
              {#if item.id === "lists" && subs.length > 0}
                <Sidebar.MenuBadge>{enabledCount}/{subs.length}</Sidebar.MenuBadge>
              {/if}
              {#if item.id === "log" && log.length > 0}
                <Sidebar.MenuBadge>{log.length}</Sidebar.MenuBadge>
              {/if}
            </Sidebar.MenuItem>
          {/each}
        </Sidebar.Menu>
      </Sidebar.Group>
    </Sidebar.Content>

    <Sidebar.Footer>
      <div class="flex items-center gap-2 rounded-xl bg-sidebar-accent px-3 py-2 text-xs group-data-[collapsible=icon]:justify-center group-data-[collapsible=icon]:px-0">
        <span class="size-2 shrink-0 rounded-full" class:bg-primary={outcome} class:bg-muted-foreground={!outcome}></span>
        <span class="truncate group-data-[collapsible=icon]:hidden">
          {outcome ? `${totalRules} Regeln` : "Nicht kompiliert"}
        </span>
      </div>
    </Sidebar.Footer>

    <Sidebar.Rail />
  </Sidebar.Root>

  <Sidebar.Inset>
    <header class="flex h-14 shrink-0 items-center gap-3 border-b px-4 md:px-6">
      <Sidebar.Trigger />
      <h1 class="truncate text-base font-semibold">{viewTitles[view]}</h1>
      <div class="ml-auto">
        {#if outcome}
          <Badge>{totalRules} Regeln</Badge>
        {:else}
          <Badge variant="secondary">Inaktiv</Badge>
        {/if}
      </div>
    </header>

    <div class="flex-1 overflow-y-auto p-4 md:p-6">
      {#if view === "dashboard"}
        <div class="flex flex-col gap-4">
          <div class="grid grid-cols-2 gap-3 lg:grid-cols-4">
            <Card.Root size="sm">
              <Card.Header class="pb-0">
                <Card.Title class="text-xs font-medium uppercase tracking-wide text-muted-foreground">DNS-Regeln</Card.Title>
              </Card.Header>
              <Card.Content>
                <div class="text-2xl font-bold tabular-nums" class:text-muted-foreground={!outcome}>
                  {outcome?.stats.dnsRules ?? "—"}
                </div>
              </Card.Content>
            </Card.Root>
            <Card.Root size="sm">
              <Card.Header class="pb-0">
                <Card.Title class="text-xs font-medium uppercase tracking-wide text-muted-foreground">Browser-Regeln</Card.Title>
              </Card.Header>
              <Card.Content>
                <div class="text-2xl font-bold tabular-nums" class:text-muted-foreground={!outcome}>
                  {outcome?.stats.browserRules ?? "—"}
                </div>
              </Card.Content>
            </Card.Root>
            <Card.Root size="sm">
              <Card.Header class="pb-0">
                <Card.Title class="text-xs font-medium uppercase tracking-wide text-muted-foreground">Safari-Regeln</Card.Title>
              </Card.Header>
              <Card.Content>
                <div class="text-2xl font-bold tabular-nums" class:text-muted-foreground={!outcome}>
                  {outcome?.stats.safariWritten ?? "—"}
                </div>
              </Card.Content>
            </Card.Root>
            <Card.Root size="sm">
              <Card.Header class="pb-0">
                <Card.Title class="text-xs font-medium uppercase tracking-wide text-muted-foreground">Übersprungen</Card.Title>
              </Card.Header>
              <Card.Content>
                <div class="text-2xl font-bold tabular-nums" class:text-muted-foreground={!outcome}>
                  {outcome?.stats.skipped ?? "—"}
                </div>
              </Card.Content>
            </Card.Root>
          </div>

          {#if storageError}
            <Alert.Root variant="destructive">
              <Alert.Title>Speicherfehler</Alert.Title>
              <Alert.Description class="font-mono text-xs break-all">
                {storageError}
              </Alert.Description>
            </Alert.Root>
          {/if}
          {#if compileError}
            <Alert.Root variant="destructive">
              <Alert.Title>Kompilierung fehlgeschlagen</Alert.Title>
              <Alert.Description class="font-mono text-xs break-all">
                {compileError}
              </Alert.Description>
            </Alert.Root>
          {/if}

          <Card.Root>
            <Card.Header>
              <Card.Title>Kompilierung</Card.Title>
              <Card.Description>
                {compiledAt ? `Zuletzt kompiliert: ${compiledAt}` : "Noch nicht kompiliert"}
              </Card.Description>
            </Card.Header>
            <Card.Content class="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
              <div class="min-w-0">
                <p class="text-xs text-muted-foreground">Ausgabe-Verzeichnis</p>
                <code class="block truncate text-xs">
                  {outcome?.outputDir ?? "—"}
                </code>
              </div>
              <Button onclick={compile} disabled={compiling || enabledCount === 0}>
                {#if compiling}<Spinner data-icon="inline-start" />{/if}
                {compiling ? "Kompiliere …" : "Kompilieren"}
              </Button>
            </Card.Content>
            <Card.Footer class="border-t text-xs text-muted-foreground">
              {#if subs.length === 0}
                <span>
                  Keine Filterlisten –
                  <Button variant="link" size="sm" class="h-auto px-0" onclick={() => (view = "lists")}>Liste hinzufügen</Button>
                </span>
              {:else}
                {enabledCount} von {subs.length} Listen aktiv
              {/if}
            </Card.Footer>
          </Card.Root>
        </div>
      {:else if view === "lists"}
        <div class="flex flex-col gap-4">
          {#if storageError}
            <Alert.Root variant="destructive">
              <Alert.Title>Speicherfehler</Alert.Title>
              <Alert.Description class="font-mono text-xs break-all">
                {storageError}
              </Alert.Description>
            </Alert.Root>
          {/if}

          <Card.Root>
            <Card.Header>
              <Card.Title>Filterlisten</Card.Title>
              <Card.Action class="flex gap-2">
                <Button variant="outline" size="sm" disabled={subs.length === 0} onclick={() => setAll(true)}>Alle an</Button>
                <Button variant="outline" size="sm" disabled={subs.length === 0} onclick={() => setAll(false)}>Alle aus</Button>
              </Card.Action>
              <Card.Description>
                {enabledCount} von {subs.length} aktiv · wirkt bei der nächsten Kompilierung
              </Card.Description>
            </Card.Header>
            <Card.Content class="flex flex-col gap-3">
              <div class="flex flex-col gap-2 sm:flex-row">
                <Input bind:value={newUrl} placeholder="https://example.com/filterlist.txt" onkeydown={(e) => e.key === "Enter" && addUrl()} />
                <Button onclick={addUrl}>
                  <PlusIcon data-icon="inline-start" />
                  Hinzufügen
                </Button>
              </div>

              {#if subs.length === 0}
                <Empty.Root class="border">
                  <Empty.Header>
                    <Empty.Title>Keine Filterlisten</Empty.Title>
                    <Empty.Description>Füge oben eine URL hinzu – z. B. eine EasyList- oder EasyPrivacy-Liste.</Empty.Description>
                  </Empty.Header>
                </Empty.Root>
              {:else}
                <Table.Root>
                  <Table.Header>
                    <Table.Row>
                      <Table.Head class="w-14">An</Table.Head>
                      <Table.Head class="w-10">#</Table.Head>
                      <Table.Head>URL</Table.Head>
                      <Table.Head class="w-14 text-right">Aktion</Table.Head>
                    </Table.Row>
                  </Table.Header>
                  <Table.Body>
                    {#each subs as s, i (s.url)}
                      <Table.Row class={!s.enabled ? "opacity-60" : ""}>
                        <Table.Cell>
                          <Switch checked={s.enabled} onCheckedChange={() => toggleUrl(s.url)} />
                        </Table.Cell>
                        <Table.Cell class="text-muted-foreground tabular-nums">
                          {i + 1}
                        </Table.Cell>
                        <Table.Cell class="font-mono text-xs">
                          <span class="block max-w-[42vw] truncate sm:max-w-[48vw] lg:max-w-[420px]" title={s.url}>
                            {s.url}
                          </span>
                        </Table.Cell>
                        <Table.Cell class="text-right">
                          <Button variant="ghost" size="icon-sm" aria-label="Liste entfernen" onclick={() => removeUrl(s.url)}>
                            <XIcon />
                          </Button>
                        </Table.Cell>
                      </Table.Row>
                    {/each}
                  </Table.Body>
                </Table.Root>
              {/if}
            </Card.Content>
          </Card.Root>

          <div class="flex flex-col gap-2 sm:flex-row sm:items-center">
            <Button onclick={compile} disabled={compiling || enabledCount === 0}>
              {#if compiling}<Spinner data-icon="inline-start" />{/if}
              {compiling ? "Kompiliere …" : "Kompilieren"}
            </Button>
            <p class="text-xs text-muted-foreground">Speichert die Listen und schreibt die Blocklisten-Dateien.</p>
          </div>
        </div>
      {:else if view === "rules"}
        <div class="flex flex-col gap-4">
          {#if storageError}
            <Alert.Root variant="destructive">
              <Alert.Title>Speicherfehler</Alert.Title>
              <Alert.Description class="font-mono text-xs break-all">
                {storageError}
              </Alert.Description>
            </Alert.Root>
          {/if}

          <Card.Root>
            <Card.Header>
              <Card.Title>Blockierregeln</Card.Title>
              <Card.Action>
                <Badge variant="secondary">{lines(blockRules).length}</Badge>
              </Card.Action>
              <Card.Description>
                Eine pro Zeile, z. B. <code class="font-mono">||ads.example.com^</code>
                für DNS oder <code class="font-mono">example.com##.banner</code>
                für Browser-Regeln.
              </Card.Description>
            </Card.Header>
            <Card.Content>
              <Textarea bind:value={blockRules} rows={10} spellcheck={false} class="[field-sizing:fixed] resize-y font-mono text-xs" placeholder={"||ads.example.com^\n||tracker.example.org^"} onchange={() => saveRules()} />
            </Card.Content>
          </Card.Root>

          <Card.Root>
            <Card.Header>
              <Card.Title>Whitelist</Card.Title>
              <Card.Action>
                <Badge variant="secondary">{lines(whitelist).length}</Badge>
              </Card.Action>
              <Card.Description>
                Zugelassene Domänen, eine pro Zeile. Diese gewinnen immer gegenüber Blockregeln (Ausnahme, <code class="font-mono">@@</code>-Regel).
              </Card.Description>
            </Card.Header>
            <Card.Content>
              <Textarea bind:value={whitelist} rows={6} spellcheck={false} class="[field-sizing:fixed] resize-y font-mono text-xs" placeholder={"good.example.com\ncdn.example.org"} onchange={() => saveRules()} />
            </Card.Content>
          </Card.Root>
        </div>
      {:else}
        <div class="flex flex-col gap-4">
          <Card.Root>
            <Card.Header>
              <Card.Title>Domäne prüfen</Card.Title>
              <Card.Description>Prüft gegen die kompilierte Blocklist</Card.Description>
            </Card.Header>
            <Card.Content class="flex flex-col gap-2 sm:flex-row">
              <Input bind:value={domain} placeholder="domain.example.com" onkeydown={(e) => e.key === "Enter" && probe()} />
              <Button onclick={probe} disabled={probing || domain.trim().length === 0}>
                {#if probing}<Spinner data-icon="inline-start" />{/if}
                {probing ? "Prüfe …" : "Prüfen"}
              </Button>
            </Card.Content>
          </Card.Root>

          {#if probeError}
            <Alert.Root variant="destructive">
              <Alert.Title>Abfrage fehlgeschlagen</Alert.Title>
              <Alert.Description class="font-mono text-xs break-all">
                {probeError}
              </Alert.Description>
            </Alert.Root>
          {/if}

          <Card.Root>
            <Card.Header>
              <Card.Title>Abfrageprotokoll</Card.Title>
              <Card.Action>
                {#if log.length > 0}
                  <Button variant="outline" size="sm" onclick={() => (log = [])}>Leeren</Button>
                {/if}
              </Card.Action>
              <Card.Description>
                Neueste zuerst · max. {MAX_LOG} Einträge
              </Card.Description>
            </Card.Header>
            <Card.Content>
              {#if log.length === 0}
                <Empty.Root class="border">
                  <Empty.Header>
                    <Empty.Title>Keine Abfragen</Empty.Title>
                    <Empty.Description>Prüfe oben eine Domäne gegen die kompilierte Blocklist.</Empty.Description>
                  </Empty.Header>
                </Empty.Root>
              {:else}
                <Table.Root>
                  <Table.Header>
                    <Table.Row>
                      <Table.Head class="w-20">Zeit</Table.Head>
                      <Table.Head>Domäne</Table.Head>
                      <Table.Head class="w-28">Ergebnis</Table.Head>
                      <Table.Head class="hidden md:table-cell">Regel</Table.Head>
                    </Table.Row>
                  </Table.Header>
                  <Table.Body>
                    {#each log as e (e.time + e.domain)}
                      <Table.Row>
                        <Table.Cell class="font-mono text-xs text-muted-foreground">
                          {e.time}
                        </Table.Cell>
                        <Table.Cell class="font-mono text-xs">
                          <span class="block max-w-[36vw] truncate sm:max-w-[42vw] lg:max-w-[320px]" title={e.domain}>
                            {e.domain}
                          </span>
                        </Table.Cell>
                        <Table.Cell>
                          <Badge variant={e.blocked ? "destructive" : "secondary"}>
                            {e.blocked ? "Blockiert" : "Erlaubt"}
                          </Badge>
                        </Table.Cell>
                        <Table.Cell class="hidden max-w-[1px] truncate font-mono text-xs text-muted-foreground md:table-cell" title={e.by ?? ""}>
                          {e.by ?? "—"}
                        </Table.Cell>
                      </Table.Row>
                    {/each}
                  </Table.Body>
                </Table.Root>
              {/if}
            </Card.Content>
          </Card.Root>
        </div>
      {/if}
    </div>
  </Sidebar.Inset>
</Sidebar.Provider>
