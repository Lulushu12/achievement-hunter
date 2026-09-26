<script lang="ts">
  let { perDay }: { perDay: [string, number][] } = $props();

  const CELL = 12;
  const GAP = 3;

  function key(d: Date) {
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  }

  const model = $derived.by(() => {
    const counts = new Map(perDay);
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    const start = new Date(today);
    start.setDate(start.getDate() - 364);
    // Align to Monday so rows are Mon..Sun.
    start.setDate(start.getDate() - ((start.getDay() + 6) % 7));
    const weeks: { key: string; count: number; future: boolean; date: Date }[][] = [];
    const months: { x: number; label: string }[] = [];
    const d = new Date(start);
    let max = 0;
    let lastMonth = -1;
    while (d <= today) {
      const week = [];
      for (let i = 0; i < 7; i++) {
        const k = key(d);
        const c = counts.get(k) ?? 0;
        max = Math.max(max, c);
        week.push({ key: k, count: c, future: d > today, date: new Date(d) });
        if (i === 0 && d.getMonth() !== lastMonth) {
          lastMonth = d.getMonth();
          months.push({ x: weeks.length, label: d.toLocaleDateString(undefined, { month: "short" }) });
        }
        d.setDate(d.getDate() + 1);
      }
      weeks.push(week);
    }
    const total = perDay.reduce((s, [, c]) => s + c, 0);
    const activeDays = perDay.filter(([, c]) => c > 0).length;
    return { weeks, months, max, total, activeDays };
  });

  function level(c: number, max: number): number {
    if (c <= 0) return 0;
    if (max <= 4) return Math.min(4, c);
    return Math.max(1, Math.ceil((c / max) * 4));
  }

  const LEVEL_FILL = [
    "var(--surface-3)",
    "color-mix(in srgb, var(--accent) 30%, var(--surface-3))",
    "color-mix(in srgb, var(--accent) 55%, var(--surface-3))",
    "color-mix(in srgb, var(--accent) 80%, var(--surface-3))",
    "var(--accent)",
  ];

  const width = $derived(28 + model.weeks.length * (CELL + GAP));
  const height = 18 + 7 * (CELL + GAP);
</script>

<div class="heatmap">
  <div class="scroll">
    <svg width="100%" viewBox="0 0 {width} {height}" style:max-width="{width * 1.35}px" role="img" aria-label="{model.total} unlocks over the last year">
      {#each model.months as m, i (i)}
        {#if i === 0 || m.x - model.months[i - 1].x > 2}
          <text x={28 + m.x * (CELL + GAP)} y="10" class="lbl">{m.label}</text>
        {/if}
      {/each}
      {#each ["Mon", "Wed", "Fri"] as w, i (w)}
        <text x="0" y={18 + (i * 2) * (CELL + GAP) + CELL - 2} class="lbl">{w}</text>
      {/each}
      {#each model.weeks as week, x (x)}
        {#each week as day, y (day.key)}
          {#if !day.future}
            <rect
              x={28 + x * (CELL + GAP)}
              y={18 + y * (CELL + GAP)}
              width={CELL}
              height={CELL}
              rx="2.5"
              fill={LEVEL_FILL[level(day.count, model.max)]}
            >
              <title>{day.count} unlock{day.count === 1 ? "" : "s"} on {day.date.toLocaleDateString(undefined, { weekday: "short", month: "short", day: "numeric", year: "numeric" })}</title>
            </rect>
          {/if}
        {/each}
      {/each}
    </svg>
  </div>
  <div class="foot">
    <span class="muted small">{model.total} unlocks · {model.activeDays} active days in the last year</span>
    <span class="spacer"></span>
    <span class="faint tiny">Less</span>
    {#each LEVEL_FILL as f, i (i)}<span class="sw" style:background={f}></span>{/each}
    <span class="faint tiny">More</span>
  </div>
</div>

<style>
  .scroll {
    overflow-x: auto;
    padding-bottom: 0.3rem;
  }
  svg {
    display: block;
  }
  .lbl {
    font-size: 9.5px;
    fill: var(--text-faint);
  }
  rect {
    shape-rendering: geometricPrecision;
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    margin-top: 0.5rem;
  }
  .sw {
    width: 11px;
    height: 11px;
    border-radius: 2.5px;
  }
</style>
