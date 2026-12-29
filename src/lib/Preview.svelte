<script lang="ts">
  // The engraving as it will look: dark dots laid over the colour of the material.
  import Working from "./Working.svelte";

  let {
    image,
    swatch = "#d9b382",
    texture = null,
    done = null,
    piece = null,
    label,
  }: {
    /** The piece itself and the picture on it: the piece's width over its height, and
     *  the picture's width and height as parts of the piece's. */
    piece?: { round: boolean; ratio: number; wide: number; high: number } | null;
    image: string | null;
    swatch?: string;
    texture?: string | null;
    /** While engraving: how much is burned so far, 0 to 1. It fills in from the bottom. */
    done?: number | null;
    label: string;
  } = $props();

  // The picture sits inside its box with bare material around it, so the burned part
  // has to be measured against the picture itself.
  let box = $state({ width: 0, height: 0 });
  let natural = $state({ width: 1, height: 1 });
  // The piece is drawn as large as fits in the frame, keeping its shape.
  let frame = $state({ width: 0, height: 0 });
  const pieceWidth = $derived(piece ? Math.min(frame.width * 0.9, frame.height * 0.9 * piece.ratio) : 0);
  const burned = $derived.by(() => {
    if (done === null) return null;
    const shown = Math.min(box.height, (box.width * natural.height) / natural.width);
    const above = (box.height - shown) / 2;
    return `inset(${above + shown * (1 - Math.min(1, Math.max(0, done)))}px 0 0 0)`;
  });
</script>

<!-- The plain colour shows at once and stays for materials that have no photograph. -->
{#snippet picture()}
  {#if image}
    <!-- While engraving, what is still to come is shown faintly under what is done. -->
    <img
      src={image}
      alt=""
      class={{ faint: burned !== null }}
      bind:clientWidth={box.width}
      bind:clientHeight={box.height}
      onload={(event) => {
        const picture = event.currentTarget as HTMLImageElement;
        natural = { width: picture.naturalWidth, height: picture.naturalHeight };
      }}
    />
    {#if burned !== null}
      <img src={image} alt="" style:clip-path={burned} />
    {/if}
  {/if}
{/snippet}

<div
  class={["preview", { bare: !!piece && !!image }]}
  style:background-color={piece && image ? null : swatch}
  style:background-image={texture && !(piece && image) ? `url("${texture}")` : null}
  bind:clientWidth={frame.width}
  bind:clientHeight={frame.height}
  role="img"
  aria-label={label}
>
  {#if !image}
    <Working />
  {:else if piece}
    <!-- The piece cut out of its material, with the picture on it at its true size. -->
    <div
      class={["piece", { round: piece.round }]}
      style:width={`${pieceWidth}px`}
      style:height={`${pieceWidth / piece.ratio}px`}
      style:background-color={swatch}
      style:background-image={texture ? `url("${texture}")` : null}
    >
      <div class="on" style:width={`${piece.wide * 100}%`} style:height={`${piece.high * 100}%`} style:left={`${(1 - piece.wide) * 50}%`} style:top={`${(1 - piece.high) * 50}%`}>{@render picture()}</div>
    </div>
  {:else}
    {@render picture()}
  {/if}
</div>

<style>
  .preview {
    background-size: cover;
    background-position: center;
    display: grid;
    /* One cell exactly the size of the frame, so a wide picture cannot push it wider. */
    grid-template: minmax(0, 1fr) / minmax(0, 1fr);
    place-items: center;
    /* A little bare material around the edge, as there would be on the real piece. */
    padding: 4%;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    min-height: 0;
    border-radius: 14px;
    overflow: hidden;
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.12);
  }
  .preview.bare {
    background: #efe8dc;
    padding: 0;
  }
  .piece {
    position: relative;
    overflow: hidden;
    background-size: cover;
    background-position: center;
    border-radius: 6px;
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.25), 0 6px 18px rgb(0 0 0 / 0.18);
  }
  .piece.round {
    border-radius: 50%;
  }
  .on {
    /* Placed by its corner, not with a transform: a transform would cut the picture
       off from the material behind it, and its white would show as white. */
    position: absolute;
    display: grid;
    grid-template: minmax(0, 1fr) / minmax(0, 1fr);
  }
  img.faint {
    opacity: 0.2;
  }
  img {
    /* Both copies of the picture share the one cell. */
    grid-area: 1 / 1;
    /* Fill the frame and let the picture shrink to fit inside it, whatever its shape. */
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    object-fit: contain;
    /* White lets the material show through; black stays dark, like a burn. */
    mix-blend-mode: multiply;
    opacity: 0.88;
  }
</style>
