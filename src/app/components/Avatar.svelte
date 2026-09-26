<script lang="ts">
  import { hashHue, initials } from "$lib/format";

  let { name, size = 22, title }: { name: string; size?: number; title?: string } = $props();
  const hue = $derived(hashHue(name));
</script>

<span
  class="av"
  style:width="{size}px"
  style:height="{size}px"
  style:font-size="{Math.max(9, size * 0.42)}px"
  style:background="hsl({hue} 55% 42%)"
  title={title ?? name}
  role="img"
  aria-label={title ?? name}
>
  {initials(name)}
</span>

<style>
  .av {
    display: inline-grid;
    place-items: center;
    border-radius: 50%;
    color: #fff;
    font-weight: 700;
    flex: none;
    border: 2px solid var(--surface);
    letter-spacing: 0.02em;
  }
</style>
