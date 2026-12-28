<script lang="ts">
  import Splash from "$lib/Splash.svelte";

  let { children } = $props();

  // The startup animation covers the program until it has played.
  let starting = $state(true);
</script>

{@render children()}

{#if starting}
  <Splash ondone={() => (starting = false)} />
{/if}
