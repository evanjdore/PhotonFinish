<script lang="ts">
  // The shape and size of the piece being engraved. Knowing it lets the previews show
  // the picture on the real piece, and lets the laser head trace the piece's own edge
  // so it can be slid into place. Sizes are kept in millimetres.
  import type { Piece } from "./api";
  import { shown, work } from "./work.svelte";

  const SHAPES: { id: Piece["shape"]; name: string }[] = [
    { id: "rectangle", name: "Rectangle" },
    { id: "circle", name: "Circle" },
    { id: "oval", name: "Oval" },
  ];
  /** Sizes a piece can sensibly have, millimetres. */
  const SMALLEST = 5;
  const LARGEST = 2000;

  let widthText = $state("");
  let heightText = $state("");
  $effect(() => {
    widthText = work.piece ? shown(work.piece.widthMm, work.unit) : "";
    heightText = work.piece ? shown(work.piece.heightMm, work.unit) : "";
  });

  const unitName = $derived(work.unit === "cm" ? "cm" : "inches");
  const unitWord = $derived(work.unit === "cm" ? "centimeters" : "inches");
  const perUnit = $derived(work.unit === "cm" ? 10 : 25.4);
  const amount = (mm: number) => `${shown(mm, work.unit)} ${unitName}`;

  function choose(shape: Piece["shape"]) {
    // Keep the size already typed; a new piece starts at a round 10 cm or 4 inches.
    const start = work.unit === "cm" ? 100 : 101.6;
    const widthMm = work.piece?.widthMm ?? start;
    work.setPiece({ shape, widthMm, heightMm: shape === "circle" ? widthMm : (work.piece?.heightMm ?? start) });
  }

  function typed(side: "width" | "height") {
    const piece = work.piece;
    if (!piece) return;
    const text = (side === "width" ? widthText : heightText).trim().replace(",", ".");
    const mm = Number(text) * perUnit;
    const before = shown(side === "width" ? piece.widthMm : piece.heightMm, work.unit);
    // Nothing typed, not a number, or not a size a piece could be: leave it as it was.
    if (text === "" || text === before || !Number.isFinite(mm) || mm < SMALLEST || mm > LARGEST) {
      widthText = shown(piece.widthMm, work.unit);
      heightText = shown(piece.heightMm, work.unit);
      return;
    }
    if (piece.shape === "circle") work.setPiece({ ...piece, widthMm: mm, heightMm: mm });
    else work.setPiece(side === "width" ? { ...piece, widthMm: mm } : { ...piece, heightMm: mm });
  }

  const onEnter = (event: KeyboardEvent) => {
    if (event.key === "Enter") (event.currentTarget as HTMLInputElement).blur();
  };
</script>

<h3>What shape is your piece?</h3>
<div class="chips">
  {#each SHAPES as each}
    <button class={["chip", { chosen: work.piece?.shape === each.id }]} aria-pressed={work.piece?.shape === each.id} onclick={() => choose(each.id)}>
      <span class={["shape", each.id]}></span>{each.name}
    </button>
  {/each}
  <button class={["chip", { chosen: !work.piece }]} aria-pressed={!work.piece} onclick={() => work.setPiece(null)}>Skip</button>
</div>
{#if work.piece}
  <div class="sizes">
    {#if work.piece.shape === "circle"}
      <label>Across <input type="text" inputmode="decimal" bind:value={widthText} onblur={() => typed("width")} onkeydown={onEnter} aria-label={`How far across the piece is, in ${unitWord}`} /></label>
    {:else}
      <label>Width <input type="text" inputmode="decimal" bind:value={widthText} onblur={() => typed("width")} onkeydown={onEnter} aria-label={`Width of the piece in ${unitWord}`} /></label>
      <label>Height <input type="text" inputmode="decimal" bind:value={heightText} onblur={() => typed("height")} onkeydown={onEnter} aria-label={`Height of the piece in ${unitWord}`} /></label>
    {/if}
    <span>{unitName}</span>
  </div>
  {#if work.pieceFit}
    <p class="hint" role="status">
      {#if !work.pieceFit.fits}
        <span class="bad">The picture is larger than your piece, so part of it would miss the piece.</span>
      {:else if work.pieceFit.spareMm !== null && work.pieceFit.spareMm >= 0.5}
        The picture fits on your piece, with {amount(work.pieceFit.spareMm)} to spare at the tightest spot.
      {:else}
        The picture fits on your piece.
      {/if}
      <button class="quiet" onclick={() => work.fillPiece()}>Make the picture fill the piece</button>
    </p>
  {/if}
{:else}
  <p class="hint">Say the shape and size to see the picture on your real piece, and to have the laser head show where the piece should sit. You can skip this.</p>
{/if}

<style>
  .shape {
    display: inline-block;
    width: 1rem;
    height: 1rem;
    border: 2px solid currentColor;
    box-sizing: border-box;
    border-radius: 2px;
    margin-right: 0.4rem;
    vertical-align: -0.15rem;
    opacity: 0.7;
  }
  .shape.circle {
    border-radius: 50%;
  }
  .shape.oval {
    width: 1.3rem;
    height: 0.85rem;
    border-radius: 50%;
    vertical-align: -0.05rem;
  }
</style>
