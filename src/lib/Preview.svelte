<script lang="ts">
  // The engraving as it will look: dark dots laid over the colour of the material.
  import Working from "./Working.svelte";

  let {
    image,
    swatch = "#d9b382",
    texture = null,
    done = null,
    label,
  }: {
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
  const burned = $derived.by(() => {
    if (done === null) return null;
    const shown = Math.min(box.height, (box.width * natural.height) / natural.width);
    const above = (box.height - shown) / 2;
    return `inset(${above + shown * (1 - Math.min(1, Math.max(0, done)))}px 0 0 0)`;
  });
</script>

<!-- The plain colour shows at once and stays for materials that have no photograph. -->
<div
  class="preview"
  style:background-color={swatch}
  style:background-image={texture ? `url("${texture}")` : null}
  role="img"
  aria-label={label}
>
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
  {:else}
    <Working />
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
