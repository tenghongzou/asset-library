<script lang="ts">
  import { onMount, tick } from 'svelte'
  import Icon from './Icon.svelte'
  import { lib, type MenuItem } from './lib.svelte'

  const at = lib.menu!
  let items = $state.raw(at.items)
  let box: HTMLDivElement
  let x = $state(at.x)
  let y = $state(at.y)
  const from = document.activeElement as HTMLElement | null

  async function place() {
    await tick()
    x = Math.max(4, Math.min(at.x, innerWidth - box.offsetWidth - 4))
    y = Math.max(4, Math.min(at.y, innerHeight - box.offsetHeight - 4))
    box.querySelector('button')?.focus()
  }
  onMount(() => void place())

  function close() {
    lib.menu = null
    from?.focus({ preventScroll: true })
  }
  function pick(it: MenuItem) {
    const next = it.act()
    if (Array.isArray(next)) {
      items = next
      void place()
    } else {
      close()
    }
  }
  function key(e: KeyboardEvent) {
    const all = [...box.querySelectorAll('button')]
    const i = all.indexOf(document.activeElement as HTMLButtonElement)
    const to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: -1 }[e.key]
    if (to != null) {
      e.preventDefault()
      all.at(to % all.length)?.focus()
    } else if (e.key === 'Escape' || e.key === 'Tab') {
      e.preventDefault()
      close()
    }
    e.stopPropagation()
  }
</script>

<svelte:window onresize={close} onblur={() => (lib.menu = null)} />
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="back" onpointerdown={close} oncontextmenu={(e) => { e.preventDefault(); close() }}></div>
<div class="menu" role="menu" tabindex="-1" bind:this={box} style:left="{x}px" style:top="{y}px" onkeydown={key}>
  {#each items as it (it.label)}
    {#if it.line}<hr />{/if}
    <button role="menuitem" class={{ danger: it.danger }} onclick={() => pick(it)}>
      {#if it.icon}<Icon name={it.icon} />{:else}<span class="gap"></span>{/if}<span class="ellipsis">{it.label}</span>
    </button>
  {/each}
</div>

<style>
  .back { position: fixed; inset: 0; z-index: 49; }
  .menu { position: fixed; z-index: 50; min-width: 200px; max-width: 320px; max-height: calc(100vh - 8px); overflow-y: auto; padding: 5px; background: var(--raised); border: 1px solid var(--control); border-radius: 8px; box-shadow: 0 8px 24px rgb(0 0 0 / 0.35); }
  button { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 30px; padding: 3px 10px; border-radius: 5px; }
  button :global(svg) { color: var(--muted); }
  button:hover, button:focus { background: var(--bg); outline: none; }
  button:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  .gap { width: 16px; }
  .danger, .danger :global(svg) { color: var(--danger); }
  hr { border: 0; border-top: 1px solid var(--line); margin: 5px 0; }
</style>
