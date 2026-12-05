<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import * as Sidebar from "$lib/components/ui/sidebar";
  import { Badge } from "$lib/components/ui/badge";
  import { appStore } from "$lib/stores/app.svelte";
  import FilterIcon from "@lucide/svelte/icons/filter";
  import GlobeIcon from "@lucide/svelte/icons/globe";
  import HistoryIcon from "@lucide/svelte/icons/history";
  import LayoutDashboardIcon from "@lucide/svelte/icons/layout-dashboard";
  import ScrollTextIcon from "@lucide/svelte/icons/scroll-text";
  import { ModeWatcher } from "mode-watcher";
  import "./layout.css";

  let { children } = $props();

  type NavId = "dashboard" | "lists" | "rules" | "log" | "browsers";

  const navItems = [
    { id: "dashboard", path: "/", label: "Dashboard", icon: LayoutDashboardIcon },
    { id: "lists", path: "/lists", label: "Filterlisten", icon: FilterIcon },
    { id: "rules", path: "/rules", label: "Eigene Regeln", icon: ScrollTextIcon },
    { id: "log", path: "/log", label: "Abfrageprotokoll", icon: HistoryIcon },
    { id: "browsers", path: "/browsers", label: "Browser", icon: GlobeIcon },
  ] as const;

  const viewTitles: Record<NavId, string> = {
    dashboard: "Dashboard",
    lists: "Filterlisten",
    rules: "Eigene Regeln",
    log: "Abfrageprotokoll",
    browsers: "Browser",
  };

  function activeId(pathname: string): NavId {
    if (pathname.startsWith("/lists")) return "lists";
    if (pathname.startsWith("/rules")) return "rules";
    if (pathname.startsWith("/log")) return "log";
    if (pathname.startsWith("/browsers")) return "browsers";
    return "dashboard";
  }

  const current = $derived(activeId(page.url.pathname));
  const title = $derived(viewTitles[current]);

  $effect(() => {
    void appStore.init();
  });
</script>

<svelte:head>
  <title>NaeroGuard</title>
</svelte:head>

<ModeWatcher defaultMode="system" />

<Sidebar.Provider>
  <Sidebar.Root collapsible="icon">
    <Sidebar.Header>
      <div class="flex h-9 items-center gap-2 px-3 group-data-[collapsible=icon]:justify-center group-data-[collapsible=icon]:px-0">
        <img src="/brand.svg" alt="" width="32" height="32" class="size-8 shrink-0" />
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
              <Sidebar.MenuButton isActive={current === item.id} tooltipContent={item.label} onclick={() => void goto(item.path)}>
                <Icon />
                <span>{item.label}</span>
              </Sidebar.MenuButton>
              {#if item.id === "lists" && appStore.subs.length > 0}
                <Sidebar.MenuBadge>{appStore.enabledCount}/{appStore.subs.length}</Sidebar.MenuBadge>
              {/if}
              {#if item.id === "log" && appStore.log.length > 0}
                <Sidebar.MenuBadge>{appStore.log.length}</Sidebar.MenuBadge>
              {/if}
            </Sidebar.MenuItem>
          {/each}
        </Sidebar.Menu>
      </Sidebar.Group>
    </Sidebar.Content>

    <Sidebar.Footer>
      <div class="flex items-center gap-2 rounded-xl bg-sidebar-accent px-3 py-2 text-xs group-data-[collapsible=icon]:justify-center group-data-[collapsible=icon]:px-0">
        <span class="size-2 shrink-0 rounded-full" class:bg-primary={appStore.outcome} class:bg-muted-foreground={!appStore.outcome}></span>
        <span class="truncate group-data-[collapsible=icon]:hidden">
          {appStore.outcome ? `${appStore.totalRules} Regeln` : "Nicht kompiliert"}
        </span>
      </div>
    </Sidebar.Footer>

    <Sidebar.Rail />
  </Sidebar.Root>

  <Sidebar.Inset>
    <header class="flex h-14 shrink-0 items-center gap-3 border-b px-4 md:px-6">
      <Sidebar.Trigger />
      <h1 class="truncate text-base font-semibold">{title}</h1>
      <div class="ml-auto">
        {#if appStore.outcome}
          <Badge>{appStore.totalRules} Regeln</Badge>
        {:else}
          <Badge variant="secondary">Inaktiv</Badge>
        {/if}
      </div>
    </header>

    <div class="flex-1 overflow-y-auto p-4 md:p-6">
      {@render children()}
    </div>
  </Sidebar.Inset>
</Sidebar.Provider>
