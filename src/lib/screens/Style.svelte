<script lang="ts">
  import Preview from "../Preview.svelte";
  import { work } from "../work.svelte";
</script>

<section>
  <h2>How should it look?</h2>
  <div class="choices">
    {#each work.styles as choice (choice.id)}
      <button class={["card", { chosen: work.style === choice.id }]} onclick={() => work.chooseStyle(choice.id)} aria-pressed={work.style === choice.id}>
        <div class="frame"><Preview image={work.stylePreviews[choice.id]} swatch={work.material?.swatch} texture={work.texture} label={`${choice.name} style preview`} /></div>
        <strong>{choice.name}</strong>
        <span>{choice.about}</span>
      </button>
    {/each}
  </div>
  <p class="hint" style:text-align="center">You can fine-tune the look and choose the size on the next step.</p>
</section>
