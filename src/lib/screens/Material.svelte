<script lang="ts">
  import PieceBoxes from "../PieceBoxes.svelte";
  import Preview from "../Preview.svelte";
  import { describeSize, describeTime, work } from "../work.svelte";
</script>

<section class="split">
  <div class="frame tall"><Preview image={work.prepared?.preview ?? null} swatch={work.material?.swatch} texture={work.texture} piece={work.onPiece} label="Preview of the engraving" /></div>
  <div class="panel">
    {#if work.testCard}
      <h2>Test a material</h2>
      <p>This engraves a card of small squares on a spare bit of the material, each square at a different power and speed. Afterwards you pick the square that came out best, and PhotonFinish uses it for that material from then on.</p>
      <h3>What are you testing?</h3>
    {:else}
      <h2>What are you engraving on?</h2>
    {/if}
    <div class="chips">
      {#each work.materials as each}
        <button class={["chip", { chosen: work.materialId === each.id }]} aria-pressed={work.materialId === each.id} onclick={() => { work.materialId = each.id; work.refresh(); }}>
          <span class="swatch" style:background={each.swatch}></span>{each.name}
        </button>
      {/each}
    </div>
    {#if work.material?.note}<p class="tip">{work.material.note}</p>{/if}
    {#if work.testCard}
      <h3>Which card?</h3>
      <div class="chips">
        <button class={["chip", { chosen: work.testCard === "full" }]} aria-pressed={work.testCard === "full"} onclick={() => work.chooseCard("full")}>Full card</button>
        <button class={["chip", { chosen: work.testCard === "small" }]} aria-pressed={work.testCard === "small"} onclick={() => work.chooseCard("small")}>Small card</button>
      </div>
      <p class="hint">{work.testCard === "full" ? "Fifty squares, plus lettering, line, spacing and shading samples and a ruler." : "Fifteen squares only. Quicker, and fits on a small offcut."}</p>
    {:else}
    <div class="background">
      {#if work.ownBackground}
        <span class="hint">The preview is shown on your own photo.</span>
        <button class="quiet" onclick={() => work.chooseBackground()} disabled={work.loadingBackground}>Change photo</button>
        <button class="quiet" onclick={() => work.clearBackground()}>Remove it</button>
      {:else}
        <button class="quiet" onclick={() => work.chooseBackground()} disabled={work.loadingBackground}>
          {work.loadingBackground ? "Opening…" : "Show the preview on a photo of my own piece"}
        </button>
      {/if}
    </div>

    <PieceBoxes />
    {/if}

    <h3>Which laser is on your engraver?</h3>
    <div class="chips">
      <button class={["chip", { chosen: work.module === "5w" }]} aria-pressed={work.module === "5w"} onclick={() => work.chooseModule("5w")}>5 watt</button>
      <button class={["chip", { chosen: work.module === "10w" }]} aria-pressed={work.module === "10w"} onclick={() => work.chooseModule("10w")}>10 watt</button>
      {#if !work.module}<span class="hint beside">Printed on the laser's label. You only need to say once.</span>{/if}
    </div>
    {#if work.prepared}
      <p class="fact">{describeSize(work.prepared)} · takes {describeTime(work.prepared.minutes)}</p>
    {/if}
  </div>
</section>
