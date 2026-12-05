<script lang="ts">
  import * as Alert from "$lib/components/ui/alert";
  import * as Card from "$lib/components/ui/card";
  import * as Empty from "$lib/components/ui/empty";
  import * as Table from "$lib/components/ui/table";
  import { Button } from "$lib/components/ui/button";
  import { Input } from "$lib/components/ui/input";
  import { Spinner } from "$lib/components/ui/spinner";
  import { Switch } from "$lib/components/ui/switch";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import XIcon from "@lucide/svelte/icons/x";
  import { appStore } from "$lib/stores/app.svelte";
</script>

<div class="flex flex-col gap-4">
  {#if appStore.storageError}
    <Alert.Root variant="destructive">
      <Alert.Title>Speicherfehler</Alert.Title>
      <Alert.Description class="font-mono text-xs break-all">
        {appStore.storageError}
      </Alert.Description>
    </Alert.Root>
  {/if}

  <Card.Root>
    <Card.Header>
      <Card.Title>Filterlisten</Card.Title>
      <Card.Action class="flex gap-2">
        <Button variant="outline" size="sm" disabled={appStore.subs.length === 0} onclick={() => appStore.setAll(true)}>
          Alle an
        </Button>
        <Button variant="outline" size="sm" disabled={appStore.subs.length === 0} onclick={() => appStore.setAll(false)}>
          Alle aus
        </Button>
      </Card.Action>
      <Card.Description>
        {appStore.enabledCount} von {appStore.subs.length} aktiv · wirkt bei der nächsten Kompilierung
      </Card.Description>
    </Card.Header>
    <Card.Content class="flex flex-col gap-3">
      <div class="flex flex-col gap-2 sm:flex-row">
        <Input
          bind:value={appStore.newUrl}
          placeholder="https://example.com/filterlist.txt"
          onkeydown={(e) => e.key === "Enter" && appStore.addUrl()}
        />
        <Button onclick={() => appStore.addUrl()}>
          <PlusIcon data-icon="inline-start" />
          Hinzufügen
        </Button>
      </div>

      {#if appStore.subs.length === 0}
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
            {#each appStore.subs as s, i (s.url)}
              <Table.Row class={!s.enabled ? "opacity-60" : ""}>
                <Table.Cell>
                  <Switch checked={s.enabled} onCheckedChange={() => appStore.toggleUrl(s.url)} />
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
                  <Button variant="ghost" size="icon-sm" aria-label="Liste entfernen" onclick={() => appStore.removeUrl(s.url)}>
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
    <Button onclick={() => void appStore.compile()} disabled={appStore.compiling || appStore.enabledCount === 0}>
      {#if appStore.compiling}<Spinner data-icon="inline-start" />{/if}
      {appStore.compiling ? "Kompiliere …" : "Kompilieren"}
    </Button>
    <p class="text-xs text-muted-foreground">Speichert die Listen und schreibt die Blocklisten-Dateien.</p>
  </div>
</div>
