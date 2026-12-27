<script lang="ts">
  import Icon from './Icon.svelte'

  let { value, label = '評分', onset }: { value: number; label?: string; onset: (v: number) => void } = $props()
</script>

<div class="stars" role="group" aria-label={label}>
  {#each [1, 2, 3, 4, 5] as n (n)}
    <button
      class={{ on: n <= value }}
      aria-label={`${n} 星`}
      aria-pressed={n === value}
      title={n === value ? '再按一次清除' : `${n} 星`}
      onclick={() => onset(n === value ? 0 : n)}><Icon name="star" fill={n <= value} /></button>
  {/each}
</div>

<style>
  .stars { display: inline-flex; }
  button { color: var(--control); width: 24px; height: 24px; display: grid; place-items: center; border-radius: 4px; }
  button:hover, .on { color: var(--accent); }
</style>
