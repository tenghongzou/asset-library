<script lang="ts">
  import { lib } from './lib.svelte'
</script>

<!-- 容器一直都在，螢幕報讀程式才會播報內容變化 -->
<div class="toast" role="status">
  {#if lib.toast}
    <div class="msg">
      <span>{lib.toast}</span>
      {#if lib.toastAction}
        <button onclick={() => { const a = lib.toastAction; lib.hush(); a?.act() }}>{lib.toastAction.label}</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .toast { position: fixed; left: 50%; bottom: 44px; translate: -50% 0; max-width: min(560px, 90vw); z-index: 30; }
  .msg { display: flex; align-items: center; gap: 14px; border: 1px solid transparent;  background: var(--text); color: var(--bg); padding: 8px 16px; border-radius: 8px; box-shadow: 0 4px 16px rgb(0 0 0 / 0.35); }
  button { font-weight: 600; text-decoration: underline; text-underline-offset: 3px; min-height: 24px; white-space: nowrap; }
  button:focus-visible { outline-color: var(--bg); }
</style>
