<script lang="ts">
  import { sized } from "../format";
  import { ui } from "../state/ui.svelte";
  import Icon from "./Icon.svelte";

  const MARGIN = 8;
  let element = $state<HTMLElement>();
  let width = $state(0);
  let height = $state(0);
  const menu = $derived(ui.menu);
  const options = $derived(!menu?.entries.some((entry) => entry.icon));
  const left = $derived(Math.max(MARGIN, Math.min(menu?.x ?? 0, window.innerWidth - width - MARGIN)));
  const top = $derived(Math.max(MARGIN, Math.min(menu?.y ?? 0, window.innerHeight - height - MARGIN)));

  $effect(() => {
    if (!element || !menu) return;
    const opener = document.activeElement as HTMLElement | null;
    (element.querySelector<HTMLElement>("[aria-checked=true]") ?? element.querySelector("button"))?.focus({ preventScroll: true });
    return () => opener?.focus({ preventScroll: true });
  });

  const close = () => (ui.menu = null);

  function onKey(event: KeyboardEvent) {
    const buttons = [...(element?.querySelectorAll("button") ?? [])];
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (event.key === "Escape" || event.key === "Tab") close();
    else if (step) buttons.at((buttons.indexOf(document.activeElement as HTMLButtonElement) + step) % buttons.length)?.focus();
    else return;
    event.preventDefault();
    event.stopPropagation();
  }
</script>

<svelte:window onblur={close} onresize={close} />

{#if menu}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="shade" onclick={close} onwheel={close} oncontextmenu={(event) => { event.preventDefault(); close(); }}></div>
  <div class={["menu", { options }]} role="menu" tabindex="-1" bind:this={element} bind:offsetWidth={width} bind:offsetHeight={height}
    style:left={`${left}px`} style:top={`${top}px`} onkeydown={onKey}>
    {#if menu.header}
      <div class="header">
        {#if menu.header.image}<img src={sized(menu.header.image, 80)} alt="" />{/if}
        <p><b class="ellipsis">{menu.header.title}</b>{#if menu.header.detail}<span class="ellipsis">{menu.header.detail}</span>{/if}</p>
      </div>
    {/if}
    {#each menu.entries as entry (entry.label)}
      <button role={options ? "menuitemradio" : "menuitem"} aria-checked={options ? !!entry.selected : undefined}
        onclick={() => { close(); entry.run(); }}>{#if entry.icon}<Icon path={entry.icon} />{/if}{entry.label}</button>
    {/each}
  </div>
{/if}

<style>
  .shade { position: fixed; z-index: 20; inset: 0; }
  .menu { position: fixed; z-index: 21; min-width: 220px; padding: 8px 0; border: 1px solid var(--divider); border-radius: var(--radius-menu); background: var(--surface); box-shadow: 0 4px 32px rgb(0 0 0 / 0.4); outline: 0; animation: appear 0.1s; }
  @keyframes appear { from { opacity: 0; } }
  .header { display: flex; align-items: center; gap: 16px; max-width: 300px; margin-bottom: 8px; padding: 8px 16px 16px; border-bottom: 1px solid var(--divider); }
  .header img { width: 40px; height: 40px; border-radius: 50%; }
  .header p { display: grid; gap: 4px; min-width: 0; margin: 0; font-size: 16px; }
  .header b { font-weight: 500; }
  .header span { color: var(--text-2); font-size: 14px; }
  button { display: flex; align-items: center; gap: 16px; width: 100%; height: 40px; padding: 0 24px 0 16px; white-space: nowrap; }
  button:hover, button:focus-visible { background: var(--hover); outline: 0; }
  .options { min-width: 0; border: 0; border-radius: 12px; }
  .options button { height: 48px; padding: 0 16px; }
  .options button[aria-checked="true"] { background: var(--hover-strong); }
</style>
