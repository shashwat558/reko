<script lang="ts">
  let {
    label,
    value,
    min,
    max,
    step = 1,
    format = (v: number) => String(v),
    onchange,
  }: {
    label: string;
    value: number;
    min: number;
    max: number;
    step?: number;
    format?: (v: number) => string;
    onchange: (v: number) => void;
  } = $props();
  const fill = $derived(`${((value - min) / (max - min)) * 100}%`);
</script>

<label class="slider">
  <span class="top"><span>{label}</span><span class="v tnum">{format(value)}</span></span>
  <input
    type="range"
    {min}
    {max}
    {step}
    {value}
    style:--fill={fill}
    oninput={(e) => onchange(Number((e.currentTarget as HTMLInputElement).value))}
  />
</label>

<style>
  .slider {
    display: block;
    padding: 4px 0;
  }
  .top {
    display: flex;
    justify-content: space-between;
    color: var(--ink-2);
    font-size: 12px;
  }
  .v {
    color: var(--ink);
    font-weight: 500;
  }
</style>
