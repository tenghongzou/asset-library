<script lang="ts">
  import { onMount } from 'svelte'
  import { desktop } from './desktop'
  import { lib } from './lib.svelte'

  let dialog: HTMLDialogElement
  onMount(() => dialog.showModal())
  const keys: [string[], string][] = [
    [['Ctrl', 'F'], '搜尋'],
    [['空白鍵'], '放大檢視，再按一次關閉'],
    [['1', '–', '5'], '評分；按 0 清除'],
    [['Shift', '點選或方向鍵'], '選取一整段'],
    [['Ctrl', '點選'], '加選或取消'],
    [['Ctrl', '方向鍵'], '只移動焦點，不改變選取'],
    [['Ctrl', 'Enter'], '加選或取消焦點所在的素材'],
    [['Ctrl', 'A'], '全選；按 Esc 取消選取'],
    [['Shift', 'F10'], '開啟右鍵選單'],
  ]
</script>

<dialog class="box" bind:this={dialog} onclose={() => (lib.help = false)} aria-labelledby="help-title">
  <div class="all">
    <h2 id="help-title">快速鍵</h2>
    <dl>
      {#each keys as [k, what] (what)}
        <dt>{#each k as p (p)}{#if p === '–'}{p}{:else}<kbd>{p}</kbd>{/if}{' '}{/each}</dt><dd>{what}</dd>
      {/each}
    </dl>
    {#if desktop}<p class="muted">把素材拖到其他程式即可使用，原檔不會被搬走。</p>{/if}
    <p class="muted small">素材庫採用 AGPL-3.0 授權，<a href="https://github.com/tenghongzou/asset-library" target="_blank" rel="noreferrer">查看原始碼</a>。介面圖示：<a href="/licenses.txt" target="_blank" rel="noreferrer">Lucide（ISC 授權）</a></p>
    <div class="end"><button class="btn" onclick={() => dialog.close()}>關閉</button></div>
  </div>
</dialog>

<style>
  .all { display: grid; gap: 14px; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 8px 16px; margin: 0; }
  dt { white-space: nowrap; }
  dd, p { margin: 0; }
  .small { font-size: 12px; }
  a { color: var(--accent); }
</style>
