<script lang="ts">
  import * as Alert from "$lib/components/ui/alert";
  import * as Card from "$lib/components/ui/card";
  import * as Empty from "$lib/components/ui/empty";
  import * as Table from "$lib/components/ui/table";
  import { Badge } from "$lib/components/ui/badge";
  import { Button } from "$lib/components/ui/button";
  import { Input } from "$lib/components/ui/input";
  import { Spinner } from "$lib/components/ui/spinner";
  import { appStore, MAX_LOG } from "$lib/stores/app.svelte";
</script>

<div class="flex flex-col gap-4">
  <Card.Root>
    <Card.Header>
      <Card.Title>Domäne prüfen</Card.Title>
      <Card.Description>Prüft gegen die kompilierte Blocklist</Card.Description>
    </Card.Header>
    <Card.Content class="flex flex-col gap-2 sm:flex-row">
      <Input
        bind:value={appStore.domain}
        placeholder="domain.example.com"
        onkeydown={(e) => e.key === "Enter" && void appStore.probe()}
      />
      <Button onclick={() => void appStore.probe()} disabled={appStore.probing || appStore.domain.trim().length === 0}>
        {#if appStore.probing}<Spinner data-icon="inline-start" />{/if}
        {appStore.probing ? "Prüfe …" : "Prüfen"}
      </Button>
    </Card.Content>
  </Card.Root>

  {#if appStore.probeError}
    <Alert.Root variant="destructive">
      <Alert.Title>Abfrage fehlgeschlagen</Alert.Title>
      <Alert.Description class="font-mono text-xs break-all">
        {appStore.probeError}
      </Alert.Description>
    </Alert.Root>
  {/if}

  <Card.Root>
    <Card.Header>
      <Card.Title>Abfrageprotokoll</Card.Title>
      <Card.Action>
        {#if appStore.log.length > 0}
          <Button variant="outline" size="sm" onclick={() => appStore.clearLog()}>Leeren</Button>
        {/if}
      </Card.Action>
      <Card.Description>
        Neueste zuerst · max. {MAX_LOG} Einträge
      </Card.Description>
    </Card.Header>
    <Card.Content>
      {#if appStore.log.length === 0}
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
            {#each appStore.log as e (e.time + e.domain)}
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
