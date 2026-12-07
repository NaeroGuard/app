<script lang="ts">
  import { goto } from "$app/navigation";
  import * as Alert from "$lib/components/ui/alert";
  import * as Card from "$lib/components/ui/card";
  import { Button } from "$lib/components/ui/button";
  import { Spinner } from "$lib/components/ui/spinner";
  import { appStore } from "$lib/stores/app.svelte";

  let compileNotice = $state(false);
</script>

<div class="flex flex-col gap-4">
  <div class="grid grid-cols-2 gap-3 lg:grid-cols-4">
    <Card.Root size="sm">
      <Card.Header class="pb-0">
        <Card.Title class="text-xs font-medium uppercase tracking-wide text-muted-foreground">DNS-Regeln</Card.Title>
      </Card.Header>
      <Card.Content>
        <div class="text-2xl font-bold tabular-nums" class:text-muted-foreground={!appStore.outcome}>
          {appStore.outcome?.stats.dnsRules ?? "—"}
        </div>
      </Card.Content>
    </Card.Root>
    <Card.Root size="sm">
      <Card.Header class="pb-0">
        <Card.Title class="text-xs font-medium uppercase tracking-wide text-muted-foreground">Browser-Regeln</Card.Title>
      </Card.Header>
      <Card.Content>
        <div class="text-2xl font-bold tabular-nums" class:text-muted-foreground={!appStore.outcome}>
          {appStore.outcome?.stats.browserRules ?? "—"}
        </div>
      </Card.Content>
    </Card.Root>
    <Card.Root size="sm">
      <Card.Header class="pb-0">
        <Card.Title class="text-xs font-medium uppercase tracking-wide text-muted-foreground">Safari-Regeln</Card.Title>
      </Card.Header>
      <Card.Content>
        <div class="text-2xl font-bold tabular-nums" class:text-muted-foreground={!appStore.outcome}>
          {appStore.outcome?.stats.safariWritten ?? "—"}
        </div>
      </Card.Content>
    </Card.Root>
    <Card.Root size="sm">
      <Card.Header class="pb-0">
        <Card.Title class="text-xs font-medium uppercase tracking-wide text-muted-foreground">Übersprungen</Card.Title>
      </Card.Header>
      <Card.Content>
        <div class="text-2xl font-bold tabular-nums" class:text-muted-foreground={!appStore.outcome}>
          {appStore.outcome?.stats.skipped ?? "—"}
        </div>
      </Card.Content>
    </Card.Root>
    <Card.Root size="sm">
      <Card.Header class="pb-0">
        <Card.Title class="text-xs font-medium uppercase tracking-wide text-muted-foreground">DNR-Regeln</Card.Title>
      </Card.Header>
      <Card.Content>
        <div class="text-2xl font-bold tabular-nums" class:text-muted-foreground={!appStore.outcome}>
          {appStore.outcome?.stats.dnrWritten ?? "—"}
        </div>
      </Card.Content>
    </Card.Root>
    <Card.Root size="sm">
      <Card.Header class="pb-0">
        <Card.Title class="text-xs font-medium uppercase tracking-wide text-muted-foreground">Firefox-Domains</Card.Title>
      </Card.Header>
      <Card.Content>
        <div class="text-2xl font-bold tabular-nums" class:text-muted-foreground={!appStore.outcome}>
          {appStore.outcome?.stats.firefoxDomains ?? "—"}
        </div>
      </Card.Content>
    </Card.Root>
  </div>

  {#if appStore.storageError}
    <Alert.Root variant="destructive">
      <Alert.Title>Speicherfehler</Alert.Title>
      <Alert.Description class="font-mono text-xs break-all">
        {appStore.storageError}
      </Alert.Description>
    </Alert.Root>
  {/if}
  {#if appStore.compileError}
    <Alert.Root variant="destructive">
      <Alert.Title>Kompilierung fehlgeschlagen</Alert.Title>
      <Alert.Description class="font-mono text-xs break-all">
        {appStore.compileError}
      </Alert.Description>
    </Alert.Root>
  {/if}

  <Card.Root>
    <Card.Header>
      <Card.Title>Kompilierung</Card.Title>
      <Card.Description>
        {appStore.compiledAt ? `Zuletzt kompiliert: ${appStore.compiledAt}` : "Noch nicht kompiliert"}
      </Card.Description>
    </Card.Header>
    <Card.Content class="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
      <div class="min-w-0">
        <p class="text-xs text-muted-foreground">Ausgabe-Verzeichnis</p>
        <code class="block truncate text-xs">
          {appStore.outcome?.outputDir ?? "—"}
        </code>
      </div>
      <Button
        onclick={() => {
          compileNotice = false;
          void appStore.compile().then(() => {
            if (appStore.compileError) compileNotice = true;
          });
        }}
        disabled={appStore.compiling || appStore.enabledCount === 0}
      >
        {#if appStore.compiling}<Spinner data-icon="inline-start" />{/if}
        {appStore.compiling ? "Kompiliere …" : "Kompilieren"}
      </Button>
    </Card.Content>
    <Card.Footer class="border-t text-xs text-muted-foreground">
      {#if appStore.subs.length === 0}
        <span>
          Keine Filterlisten –
          <Button variant="link" size="sm" class="h-auto px-0" onclick={() => void goto("/lists")}>
            Liste hinzufügen
          </Button>
        </span>
      {:else}
        {appStore.enabledCount} von {appStore.subs.length} Listen aktiv
      {/if}
    </Card.Footer>
  </Card.Root>

  <Card.Root>
    <Card.Header>
      <Card.Title>Browser-Bridge</Card.Title>
      <Card.Description>
        Native Messaging verbindet die App mit den Browser-Extension.
        Standard-Pfade werden beim Start installiert; eigene Profile und
        seltene Browser pflegst du auf der Browser-Seite.
      </Card.Description>
    </Card.Header>
    <Card.Content>
      <Button variant="outline" onclick={() => void goto("/browsers")}>
        Browser-Einstellungen öffnen
      </Button>
    </Card.Content>
  </Card.Root>
</div>
