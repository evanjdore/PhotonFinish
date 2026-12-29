<script lang="ts">
  // The test card as it was engraved, with each power and speed square a button, for
  // saying which one came out best.
  import type { Square } from "./api";

  let { image, ratio, squares, chosen, choose }: { image: string; ratio: number; squares: Square[]; chosen: Square | null; choose: (square: Square) => void } = $props();
</script>

<div class="card" style:aspect-ratio={ratio}>
  <img src={image} alt="The test card" />
  {#each squares as square}
    <button
      class={{ chosen: chosen === square }}
      style:left="{square.left * 100}%"
      style:top="{square.top * 100}%"
      style:width="{square.width * 100}%"
      style:height="{square.height * 100}%"
      aria-pressed={chosen === square}
      aria-label="Power {square.power_percent}%, speed {square.speed_mm_min}"
      onclick={() => choose(square)}
    ></button>
  {/each}
</div>

<style>
  .card {
    position: relative;
    max-width: 100%;
    max-height: 100%;
    margin: auto;
    background: #fff;
    border-radius: 8px;
    overflow: hidden;
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
  }
  button {
    position: absolute;
    padding: 0;
    border: 0;
    border-radius: 3px;
    background: transparent;
    cursor: pointer;
  }
  button:hover {
    outline: 3px solid #f0a53a;
  }
  button.chosen {
    outline: 4px solid #d9480f;
    outline-offset: 2px;
  }
</style>
