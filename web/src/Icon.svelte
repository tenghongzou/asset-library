<script lang="ts">
  const paths = {
    plus: 'M8 3v10M3 8h10',
    close: 'M4 4l8 8M12 4l-8 8',
    edit: 'M3 13l.7-3L10.5 3.2l2.3 2.3L6 12.3 3 13z',
    trash: 'M3 4.5h10M6 4.5V3h4v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5',
    refresh: 'M13 8a5 5 0 1 1-1.5-3.6M13 2.5v3h-3',
    right: 'M6 3.5L10.5 8 6 12.5',
    left: 'M10 3.5L5.5 8 10 12.5',
    up: 'M8 13V3M4 7l4-4 4 4',
    down: 'M8 3v10M4 9l4 4 4-4',
  }
  let { name }: { name: keyof typeof paths } = $props()
</script>

<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d={paths[name]} />
</svg>
