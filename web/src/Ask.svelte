<script lang="ts">
  import { onMount } from 'svelte'
  import { lib } from './lib.svelte'

  // 每個問題各掛載一次，內容不會中途改變
  const q = lib.question!
  let dialog: HTMLDialogElement
  let text = $state(q.input ?? '')
  let answer: string | null = null

  onMount(() => dialog.showModal())
  function submit(e: Event) {
    e.preventDefault()
    answer = text
    dialog.close()
  }
</script>

<dialog class="box" bind:this={dialog} onclose={() => q.done(answer)} aria-labelledby="ask-title" aria-describedby={q.body ? 'ask-body' : undefined}>
  <form onsubmit={submit}>
    <h2 id="ask-title">{q.title}</h2>
    {#if q.body}<p id="ask-body">{q.body}</p>{/if}
    {#if q.input != null}<input type="text" aria-label="名稱" maxlength="100" bind:value={text} />{/if}
    <div class="end">
      <button type="button" class="btn" onclick={() => dialog.close()}>取消</button>
      <button class={['btn', q.danger ? 'danger' : 'primary']} disabled={q.input != null && !text.trim()}>{q.ok}</button>
    </div>
  </form>
</dialog>

<style>
  form { display: grid; gap: 14px; }
  p { margin: 0; white-space: pre-line; }
</style>
