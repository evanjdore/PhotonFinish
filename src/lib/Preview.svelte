<script lang="ts">
  // The engraving as it will look: dark dots laid over the colour of the material.
  import Working from "./Working.svelte";

  let {
    image,
    swatch = "#d9b382",
    texture = null,
    label,
  }: { image: string | null; swatch?: string; texture?: string | null; label: string } = $props();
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
    <img src={image} alt="" />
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
  img {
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
