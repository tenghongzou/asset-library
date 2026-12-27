<script lang="ts">
  let { value, label = '評分', onset }: { value: number; label?: string; onset: (v: number) => void } = $props()
</script>

<div class="stars" role="group" aria-label={label}>
  {#each [1, 2, 3, 4, 5] as n (n)}
    <button
      class={{ on: n <= value }}
      aria-label={`${n} 星`}
      aria-pressed={n === value}
      title={n === value ? '再按一次清除' : `${n} 星`}
      onclick={() => onset(n === value ? 0 : n)}>★</button>
  {/each}
</div>

<style>
  .stars { display: inline-flex; }
  button { color: var(--line); font-size: 17px; line-height: 1; padding: 3px 2px; }
  button:hover, .on { color: var(--accent); }
</style>
