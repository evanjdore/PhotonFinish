<script lang="ts">
  // Fine-tuning how the chosen style looks, and how big the engraving is. Only the
  // controls that mean something for the style are shown.
  import Preview from "../Preview.svelte";
  import SizeBoxes from "../SizeBoxes.svelte";
  import { work } from "../work.svelte";

  const style = $derived(work.style);
  const design = $derived(work.isDesign);
  // Sliders run in whole stops; the picture code takes finer numbers.
  const stops = (get: () => number, set: (value: number) => void, perStop: number) => ({
    get value() {
      return Math.round(get() / perStop);
    },
    set value(stop: number) {
      set(stop * perStop);
    },
  });
  const darkness = stops(() => work.appearance.darkness, (v) => (work.appearance.darkness = v), 0.2);
  const contrast = stops(() => work.appearance.contrast, (v) => (work.appearance.contrast = v), 0.2);
  const cutoff = stops(() => work.appearance.cutoff, (v) => (work.appearance.cutoff = v), 0.2);
  const lines = stops(() => work.appearance.lines, (v) => (work.appearance.lines = v), 0.5);
</script>

<section class="split">
  <div class="frame tall"><Preview image={work.prepared?.preview ?? null} swatch={work.material?.swatch} texture={work.texture} piece={work.onPiece} label="Preview of the engraving" /></div>
  <div class="panel">
    <h2>Fine-tune the look</h2>
    <div class="sliders">
      {#if style === "photo" || style === "sketch"}
        {#if style === "sketch"}
          <span class="name">How much detail</span>
          <label>
            <span>Less</span>
            <input type="range" min="-2" max="2" step="1" bind:value={work.appearance.sketchDetail} onchange={() => work.refresh()} aria-label="How much detail in the drawing" />
            <span>More</span>
          </label>
          <span class="hint">The drawing is made again each time this moves, which takes a few seconds.</span>
        {/if}
        <label>
          <span>Lighter</span>
          <input type="range" min="-10" max="10" step="1" bind:value={darkness.value} oninput={work.refreshSoon} aria-label="Lighter or darker" />
          <span>Darker</span>
        </label>
        {#if style === "photo"}
          <label>
            <span>Softer</span>
            <input type="range" min="-10" max="10" step="1" bind:value={contrast.value} oninput={work.refreshSoon} aria-label="Softer or stronger contrast" />
            <span>Stronger</span>
          </label>
        {/if}
      {:else if style === "bold"}
        <span class="name">{design ? "How much is filled in" : "Where black ends and white begins"}</span>
        <label>
          <span>Less black</span>
          <input type="range" min="-10" max="10" step="1" bind:value={cutoff.value} oninput={work.refreshSoon} aria-label="How much of the picture is black" />
          <span>More black</span>
        </label>
      {:else if style === "outline" && !design}
        <span class="name">How many lines</span>
        <label>
          <span>Fewer</span>
          <input type="range" min="-6" max="6" step="1" bind:value={lines.value} oninput={work.refreshSoon} aria-label="How many lines" />
          <span>More</span>
        </label>
        <span class="name">Leave out small specks</span>
        <label>
          <span>Keep all</span>
          <input type="range" min="0" max="10" step="0.5" bind:value={work.appearance.speckMm} oninput={work.refreshSoon} aria-label="Leave out lines shorter than this" />
          <span>{work.appearance.speckMm === 0 ? "Nothing left out" : `Under ${work.appearance.speckMm} mm`}</span>
        </label>
      {:else}
        <p class="hint">A design's own lines are engraved just as they are drawn, so there is nothing to adjust here but the size.</p>
      {/if}
    </div>
    {#if !design && work.canCutOut}
      <label class="tick left">
        <input type="checkbox" bind:checked={work.appearance.removeBackground} onchange={() => work.refresh()} />
        <span>
          Remove the background
          <small>Engraves only the main subject and leaves what is behind it blank.</small>
        </span>
      </label>
    {/if}

    <h3>How big?</h3>
    <SizeBoxes />
  </div>
</section>
