<script lang="ts">
  // The steps across the top. Any step already reached is a button; the rest say why
  // they cannot be opened yet, on hover and when pressed.
  import { STEPS, work } from "./work.svelte";
</script>

<ol class="steps" aria-label="Steps">
  {#each work.steps as name, index}
    {@const reason = work.whyNot(name)}
    <li class={{ current: name === work.step && !work.showEngraver, done: work.reached >= STEPS.indexOf(name) && name !== work.step }}>
      <button
        aria-current={name === work.step ? "step" : undefined}
        aria-disabled={reason ? "true" : undefined}
        title={reason ?? undefined}
        onclick={() => work.go(name)}
      >
        <span class="dot">{index + 1}</span>{name}
      </button>
    </li>
  {/each}
</ol>
