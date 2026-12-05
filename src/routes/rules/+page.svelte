<script lang="ts">
  import * as Alert from "$lib/components/ui/alert";
  import * as Card from "$lib/components/ui/card";
  import { Badge } from "$lib/components/ui/badge";
  import { Textarea } from "$lib/components/ui/textarea";
  import { appStore, lines } from "$lib/stores/app.svelte";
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
      <Card.Title>Blockierregeln</Card.Title>
      <Card.Action>
        <Badge variant="secondary">{lines(appStore.blockRules).length}</Badge>
      </Card.Action>
      <Card.Description>
        Eine pro Zeile, z. B. <code class="font-mono">||ads.example.com^</code>
        für DNS oder <code class="font-mono">example.com##.banner</code>
        für Browser-Regeln.
      </Card.Description>
    </Card.Header>
    <Card.Content>
      <Textarea
        bind:value={appStore.blockRules}
        rows={10}
        spellcheck={false}
        class="[field-sizing:fixed] resize-y font-mono text-xs"
        placeholder={"||ads.example.com^\n||tracker.example.org^"}
        onchange={() => void appStore.saveRules()}
      />
    </Card.Content>
  </Card.Root>

  <Card.Root>
    <Card.Header>
      <Card.Title>Whitelist</Card.Title>
      <Card.Action>
        <Badge variant="secondary">{lines(appStore.whitelist).length}</Badge>
      </Card.Action>
      <Card.Description>
        Zugelassene Domänen, eine pro Zeile. Diese gewinnen immer gegenüber Blockregeln (Ausnahme, <code class="font-mono">@@</code>-Regel).
      </Card.Description>
    </Card.Header>
    <Card.Content>
      <Textarea
        bind:value={appStore.whitelist}
        rows={6}
        spellcheck={false}
        class="[field-sizing:fixed] resize-y font-mono text-xs"
        placeholder={"good.example.com\ncdn.example.org"}
        onchange={() => void appStore.saveRules()}
      />
    </Card.Content>
  </Card.Root>
</div>
