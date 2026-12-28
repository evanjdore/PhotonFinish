<script lang="ts">
  // The engraving as it will look: dark dots laid over the colour of the material.
  let { image, swatch = "#d9b382", label }: { image: string | null; swatch?: string; label: string } = $props();
</script>

<div class="preview" style:background={swatch} role="img" aria-label={label}>
  {#if image}
    <img src={image} alt="" />
  {:else}
    <span class="working">Working…</span>
  {/if}
</div>

<style>
  .preview {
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
  .working {
    color: rgb(0 0 0 / 0.55);
    font-size: 1.1rem;
  }
</style>
