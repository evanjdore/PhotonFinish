<script lang="ts">
  import { work } from "../work.svelte";
</script>

<section class="centre">
  <h2>What would you like to engrave?</h2>
  <div class="kinds">
    <div class="kind">
      <h3>A photo or picture</h3>
      <p>A photograph, drawing or scan. You choose how it should look.</p>
      <button class="big primary" onclick={() => work.choosePicture()} disabled={work.loading}>
        {work.loading ? "Opening…" : "Choose a picture"}
      </button>
    </div>
    <div class="kind">
      <h3>A ready-made design</h3>
      <p>A logo or lettering saved as an SVG or Silhouette Studio file. It is engraved exactly as drawn.</p>
      <button class="big primary" onclick={() => work.chooseDesign()} disabled={work.loading}>
        {work.loading ? "Opening…" : "Choose a design"}
      </button>
    </div>
  </div>
  <p class="hint">Or drag a file from a folder and drop it anywhere on this window.</p>
  {#if work.hasPicture}
    <button class="quiet" onclick={() => work.keepPicture()}>Keep the {work.isDesign ? "design" : "picture"} I already chose</button>
  {/if}
  <div class="row">
    <button class="big" onclick={() => work.chooseProject()} disabled={work.loading}>Open a saved project</button>
    <button class="big" onclick={() => work.startTestCard()} disabled={work.loading}>Test a material</button>
    <button class="big" onclick={() => (work.showEngraver = true)}>See and move the engraver</button>
  </div>
</section>
