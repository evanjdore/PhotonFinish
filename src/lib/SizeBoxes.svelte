<script lang="ts">
  // The size of the engraving, as a width and a height that always keep the picture's
  // own proportions. Typing in one box sets the other when the box is left or Enter is
  // pressed. Sizes are kept in millimetres and shown in centimetres or inches.
  import { api } from "./api";
  import { shown, work } from "./work.svelte";

  let widthText = $state("");
  let heightText = $state("");
  let message = $state("");

  // The height always comes from the width and the picture's true shape, so going
  // back and forth between the boxes never drifts.
  const heightMm = $derived(work.widthMm * work.aspect);
  $effect(() => {
    widthText = shown(work.widthMm, work.unit);
    heightText = shown(heightMm, work.unit);
  });

  const pair = (widthMm: number, mmHigh: number) => `${shown(widthMm, work.unit)} × ${shown(mmHigh, work.unit)} ${work.unit === "cm" ? "cm" : "inches"}`;

  async function typed(side: "width" | "height") {
    const text = (side === "width" ? widthText : heightText).trim().replace(",", ".");
    const value = Number(text);
    const before = shown(side === "width" ? work.widthMm : heightMm, work.unit);
    // Nothing typed, or not a number: leave the size as it was.
    if (text === "" || !Number.isFinite(value) || text === before) {
      widthText = shown(work.widthMm, work.unit);
      heightText = shown(heightMm, work.unit);
      return;
    }
    try {
      const size = await api.sizeFrom(side, value * (work.unit === "cm" ? 10 : 25.4), work.materialId, work.module ?? "5w", { ...work.advanced });
      message =
        size.corrected === "big"
          ? `That is bigger than the engraver can reach, so it was set to the largest that fits: ${pair(size.width_mm, size.height_mm)}.`
          : size.corrected === "small"
            ? `That is too small to engrave well, so it was set to the smallest size: ${pair(size.width_mm, size.height_mm)}.`
            : "";
      work.widthMm = size.width_mm;
      widthText = shown(size.width_mm, work.unit);
      heightText = shown(size.height_mm, work.unit);
      await work.refresh();
    } catch (error) {
      work.say(error);
    }
  }

  const onEnter = (event: KeyboardEvent) => {
    if (event.key === "Enter") (event.currentTarget as HTMLInputElement).blur();
  };
</script>

<div class="sizes">
  <label>Width <input type="text" inputmode="decimal" bind:value={widthText} onblur={() => typed("width")} onkeydown={onEnter} aria-label={`Width in ${work.unit === "cm" ? "centimeters" : "inches"}`} /></label>
  <label>Height <input type="text" inputmode="decimal" bind:value={heightText} onblur={() => typed("height")} onkeydown={onEnter} aria-label={`Height in ${work.unit === "cm" ? "centimeters" : "inches"}`} /></label>
  <div class="chips">
    <button class={["chip", { chosen: work.unit === "cm" }]} aria-pressed={work.unit === "cm"} onclick={() => work.chooseUnit("cm")}>cm</button>
    <button class={["chip", { chosen: work.unit === "in" }]} aria-pressed={work.unit === "in"} onclick={() => work.chooseUnit("in")}>inches</button>
  </div>
</div>
{#if message}
  <p class="tip" role="status">{message}</p>
{:else if work.prepared}
  <p class="hint">Keeps the picture's shape. The largest that fits is {shown(work.prepared.max_width_mm, work.unit)} {work.unit === "cm" ? "cm" : "inches"} wide.</p>
{/if}
