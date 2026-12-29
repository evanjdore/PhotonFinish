<script lang="ts">
  // How far the laser head can travel: read from the engraver, and changeable by hand
  // for an engraver that reports it wrongly. Sizes are kept in millimetres.
  import { shown, work } from "./work.svelte";

  const area = $derived(work.machine?.area ?? null);
  let changing = $state(false);
  let widthText = $state("");
  let depthText = $state("");
  let sure = $state(false);

  const unitName = $derived(work.unit === "cm" ? "cm" : "in");
  const unitWord = $derived(work.unit === "cm" ? "centimeters" : "inches");
  const both = (widthMm: number, depthMm: number) =>
    `${(widthMm / 10).toFixed(0)} × ${(depthMm / 10).toFixed(0)} cm (${(widthMm / 25.4).toFixed(1)} × ${(depthMm / 25.4).toFixed(1)} in)`;
  const toMm = (text: string) => Number(text.trim().replace(",", ".")) * (work.unit === "cm" ? 10 : 25.4);

  const typedMm = $derived({ width: toMm(widthText), depth: toMm(depthText) });
  const valid = $derived(Number.isFinite(typedMm.width) && Number.isFinite(typedMm.depth) && typedMm.width > 0 && typedMm.depth > 0);
  /** Larger than the engraver says it can travel: the head could be driven into the frame. */
  const larger = $derived(
    valid && !!area?.reported && (typedMm.width > area.reported[0] + 0.5 || typedMm.depth > area.reported[1] + 0.5),
  );

  function open() {
    if (!area) return;
    widthText = shown(area.width_mm, work.unit);
    depthText = shown(area.depth_mm, work.unit);
    sure = false;
    changing = true;
  }

  async function use() {
    if (!valid) return;
    if (larger && !sure) {
      sure = true;
      return;
    }
    if (await work.setWorkingArea(typedMm.width, typedMm.depth)) changing = false;
  }

  async function reported() {
    if (await work.setWorkingArea(null, null)) changing = false;
  }
</script>

{#if !area}
  <span>Not known yet</span>
{:else if !changing}
  <span>
    {both(area.width_mm, area.depth_mm)}{#if !work.practice}<span class="from">, {area.typed ? "as you typed" : "as the engraver reports"}</span>{/if}
  </span>
  {#if !work.practice}
    <button class="quiet change" onclick={open} disabled={!!work.job}>Change</button>
  {/if}
{:else}
  <div class="sizes">
    <label>Width <input type="text" inputmode="decimal" bind:value={widthText} oninput={() => (sure = false)} aria-label={`Working area width in ${unitWord}`} /> {unitName}</label>
    <label>Depth <input type="text" inputmode="decimal" bind:value={depthText} oninput={() => (sure = false)} aria-label={`Working area depth in ${unitWord}`} /> {unitName}</label>
    <button class="chip chosen" onclick={use} disabled={!valid}>{larger && sure ? "Use these anyway" : "Use these"}</button>
    <button class="quiet change" onclick={() => (changing = false)}>Cancel</button>
  </div>
  <p class="hint">Measure how far the laser can travel left to right, and front to back.</p>
  {#if larger}
    <p class="hint bad">
      That is larger than the engraver reports{area.reported ? ` (${both(area.reported[0], area.reported[1])})` : ""}. If it is wrong, the laser head could be driven into the frame.
      {sure ? "Press again to use it." : ""}
    </p>
  {/if}
  {#if area.typed && area.reported}
    <button class="quiet change" onclick={reported}>Use what the engraver reports: {both(area.reported[0], area.reported[1])}</button>
  {/if}
{/if}

<style>
  .from {
    font-weight: 400;
    color: #7a6a57;
  }
  .change {
    margin-left: 0.6rem;
    padding: 0;
    font-weight: 600;
  }
  .sizes input {
    width: 4.5rem;
  }
  p.hint {
    font-weight: 400;
    margin: 0.3rem 0 0;
  }
</style>
