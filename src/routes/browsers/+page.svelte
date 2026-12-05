<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import * as Alert from "$lib/components/ui/alert";
  import * as Card from "$lib/components/ui/card";
  import { Badge } from "$lib/components/ui/badge";
  import { Button } from "$lib/components/ui/button";
  import { Input } from "$lib/components/ui/input";
  import { Spinner } from "$lib/components/ui/spinner";
  import {
    detectOs,
    examplePaths,
    OS_LABELS,
    type BrowserCandidate,
    type OsId,
  } from "$lib/native-messaging";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import XIcon from "@lucide/svelte/icons/x";
  import LightbulbIcon from "@lucide/svelte/icons/lightbulb";
  import CheckIcon from "@lucide/svelte/icons/check";

  let os = $state<OsId>("unknown");
  let browsers = $state<BrowserCandidate[]>([]);
  let customPaths = $state<string[]>([]);
  let newPath = $state("");
  let busy = $state(false);
  let pathError = $state<string | null>(null);

  const osLabel = $derived(OS_LABELS[os]);

  const detected = $derived(
    browsers.filter((b) => b.detected || b.installed || b.custom),
  );
  const suggestions = $derived(
    browsers.filter(
      (b) => b.source === "scanned" && b.detected && !b.custom && !b.installed,
    ),
  );
  const notInstalled = $derived(detected.filter((b) => !b.installed));

  $effect(() => {
    void load();
  });

  async function load() {
    os = await detectOs();
    try {
      browsers = await invoke<BrowserCandidate[]>("detect_browsers");
      customPaths = await invoke<string[]>("list_custom_host_paths");
      pathError = null;
    } catch (e) {
      pathError = String(e);
    }
  }

  async function acceptSuggestion(browser: BrowserCandidate) {
    await addPath(browser.hostPath);
  }

  function useExample(path: string) {
    newPath = path;
  }

  async function addPath(path: string) {
    const p = path.trim();
    if (!p || busy) return;
    busy = true;
    pathError = null;
    try {
      await invoke<string>("add_custom_host_path", { path: p });
      newPath = "";
      await load();
    } catch (e) {
      pathError = String(e);
    } finally {
      busy = false;
    }
  }

  async function removePath(p: string) {
    busy = true;
    pathError = null;
    try {
      await invoke<void>("remove_custom_host_path", { path: p });
      await load();
    } catch (e) {
      pathError = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="flex flex-col gap-4">
  <Card.Root>
    <Card.Header>
      <Card.Title class="flex items-center gap-2">
        Browser-Bridge
        <Badge variant="secondary">{osLabel}</Badge>
      </Card.Title>
      <Card.Description>
        NaeroGuard schreibt das Native-Messaging-Manifest nur in Browser-Ordner,
        die es auf diesem System erkennt. Unbekannte Profile werden als Vorschlag
        angeboten.
      </Card.Description>
    </Card.Header>
    <Card.Content class="flex flex-col gap-4">
      {#if pathError}
        <Alert.Root variant="destructive">
          <Alert.Title>Pfad-Fehler</Alert.Title>
          <Alert.Description class="font-mono text-xs break-all">{pathError}</Alert.Description>
        </Alert.Root>
      {/if}

      {#if notInstalled.length > 0}
        <Alert.Root>
          <LightbulbIcon data-icon="inline-start" />
          <Alert.Title>{notInstalled.length} erkannt, aber nicht installiert</Alert.Title>
          <Alert.Description>
            Manifest fehlt in diesen Ordnern – mit „Installieren“ nachziehen.
          </Alert.Description>
        </Alert.Root>
      {/if}

      <section class="flex flex-col gap-2">
        <div class="flex items-center gap-2">
          <h2 class="text-sm font-medium">Erkannte Browser</h2>
          <Badge variant="outline">{detected.length}</Badge>
        </div>
        <p class="text-xs text-muted-foreground">
          Profil-Ordner vorhanden – wird beim Start bzw. per Knopf mit der Bridge versehen.
        </p>
        {#if detected.length === 0}
          <p class="text-xs text-muted-foreground">Keine Browser erkannt.</p>
        {:else}
          <ul class="flex flex-col gap-2">
            {#each detected as b (b.hostPath)}
              <li class="flex flex-col gap-2 rounded-lg border px-3 py-2 sm:flex-row sm:items-center sm:gap-3">
                <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                  <div class="flex flex-wrap items-center gap-1.5">
                    <span class="text-xs font-medium">{b.name}</span>
                    <Badge variant="secondary" class="text-[10px]">{b.engine}</Badge>
                    {#if b.source === "well-known"}
                      <Badge variant="outline" class="text-[10px]">Standard</Badge>
                    {:else if b.source === "custom"}
                      <Badge variant="outline" class="text-[10px]">Eigener</Badge>
                    {:else}
                      <Badge variant="outline" class="text-[10px]">Scan</Badge>
                    {/if}
                    {#if b.installed}
                      <Badge class="gap-1 text-[10px]">
                        <CheckIcon data-icon="inline-start" />
                        Installiert
                      </Badge>
                    {/if}
                  </div>
                  <code class="truncate font-mono text-xs text-muted-foreground" title={b.hostPath}>
                    {b.hostPath}
                  </code>
                </div>
                <div class="flex shrink-0 items-center gap-2">
                  {#if !b.installed}
                    <Button
                      size="sm"
                      disabled={busy}
                      onclick={() => void addPath(b.hostPath)}
                    >
                      {#if busy}<Spinner data-icon="inline-start" />{/if}
                      Installieren
                    </Button>
                  {/if}
                  {#if b.custom}
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      aria-label="Pfad entfernen"
                      disabled={busy}
                      onclick={() => void removePath(b.hostPath)}
                    >
                      <XIcon />
                    </Button>
                  {/if}
                </div>
              </li>
            {/each}
          </ul>
        {/if}
      </section>

      {#if suggestions.length > 0}
        <section class="flex flex-col gap-2">
          <div class="flex items-center gap-2">
            <h2 class="text-sm font-medium">Vorschläge</h2>
            <Badge variant="outline">{suggestions.length}</Badge>
          </div>
          <p class="text-xs text-muted-foreground">
            Am System erkannte Chromium-/Firefox-Profile, die noch nicht in der
            Standardliste stehen.
          </p>
          <ul class="flex flex-col gap-2">
            {#each suggestions as b (b.hostPath)}
              <li class="flex flex-col gap-2 rounded-lg border border-dashed px-3 py-2 sm:flex-row sm:items-center sm:gap-3">
                <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                  <div class="flex flex-wrap items-center gap-1.5">
                    <span class="text-xs font-medium">{b.name}</span>
                    <Badge variant="secondary" class="text-[10px]">{b.engine}</Badge>
                  </div>
                  <code class="truncate font-mono text-xs text-muted-foreground" title={b.hostPath}>
                    {b.hostPath}
                  </code>
                  {#if b.root}
                    <span class="text-[11px] text-muted-foreground/80" title={b.root}>
                      Profil: {b.root}
                    </span>
                  {/if}
                </div>
                <Button
                  variant="outline"
                  size="sm"
                  class="shrink-0"
                  disabled={busy}
                  onclick={() => void acceptSuggestion(b)}
                >
                  Hinzufügen
                </Button>
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      <section class="flex flex-col gap-2">
        <div class="flex items-center gap-2">
          <h2 class="text-sm font-medium">Eigene Pfade</h2>
          <Badge variant="outline">{customPaths.length}</Badge>
        </div>
        <p class="text-xs text-muted-foreground">
          Manuelles Ziel für seltene Browser oder einzelne Profile.
        </p>

        <div class="flex flex-col gap-2 sm:flex-row">
          <Input
            bind:value={newPath}
            placeholder="Pfad zum NativeMessagingHosts-Ordner"
            onkeydown={(e) => e.key === "Enter" && void addPath(newPath)}
          />
          <Button
            onclick={() => void addPath(newPath)}
            disabled={busy || newPath.trim().length === 0}
          >
            {#if busy}<Spinner data-icon="inline-start" />{/if}
            <PlusIcon data-icon="inline-start" />
            Hinzufügen
          </Button>
        </div>

        {#if customPaths.length === 0}
          <p class="text-xs text-muted-foreground">Keine eigenen Pfade konfiguriert.</p>
        {:else}
          <ul class="flex flex-col gap-2">
            {#each customPaths as p (p)}
              <li class="flex items-center gap-2 rounded-lg border px-3 py-2">
                <Badge variant="outline" class="shrink-0">Eigener</Badge>
                <code class="min-w-0 flex-1 truncate font-mono text-xs" title={p}>{p}</code>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  aria-label="Pfad entfernen"
                  disabled={busy}
                  onclick={() => void removePath(p)}
                >
                  <XIcon />
                </Button>
              </li>
            {/each}
          </ul>
        {/if}
      </section>

      <section class="flex flex-col gap-2">
        <h2 class="text-sm font-medium">Beispiele für {osLabel}</h2>
        <p class="text-xs text-muted-foreground">
          Fallback, falls die automatische Erkennung nichts findet. Klick füllt den Pfad oben ein.
        </p>
        <ul class="flex flex-col gap-2">
          {#each examplePaths(os) as ex (ex.path)}
            <li class="flex flex-col gap-1 rounded-lg border px-3 py-2 sm:flex-row sm:items-center sm:gap-3">
              <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                <span class="text-xs font-medium">{ex.browser}</span>
                <code class="truncate font-mono text-xs text-muted-foreground" title={ex.path}>
                  {ex.path}
                </code>
                {#if ex.note}
                  <span class="text-[11px] text-muted-foreground/80">{ex.note}</span>
                {/if}
              </div>
              <Button
                variant="outline"
                size="sm"
                class="shrink-0"
                onclick={() => useExample(ex.path)}
              >
                Verwenden
              </Button>
            </li>
          {/each}
        </ul>
      </section>
    </Card.Content>
  </Card.Root>
</div>
