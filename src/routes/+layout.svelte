<script lang="ts">
  import Splash from "$lib/Splash.svelte";

  let { children } = $props();

  // The startup animation covers the program until it has played.
  let starting = $state(true);
</script>

<!-- The program starts its work underneath straight away, but cannot be clicked or
     typed into until the animation is out of the way. -->
<div class="program" inert={starting}>
  {@render children()}
</div>

{#if starting}
  <Splash ondone={() => (starting = false)} />
{/if}

<style>
  .program {
    display: contents;
  }
</style>
