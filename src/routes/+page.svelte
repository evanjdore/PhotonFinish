<script lang="ts">
  // The window: the steps across the top, one screen at a time in the middle, and
  // Back and Next along the bottom. Each screen is its own file in $lib/screens.
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import "../app.css";
  import logo from "$lib/assets/logo.svg";
  import StepsBar from "$lib/StepsBar.svelte";
  import Appearance from "$lib/screens/Appearance.svelte";
  import Burn from "$lib/screens/Burn.svelte";
  import Check from "$lib/screens/Check.svelte";
  import Engraver from "$lib/screens/Engraver.svelte";
  import Material from "$lib/screens/Material.svelte";
  import Pick from "$lib/screens/Pick.svelte";
  import Place from "$lib/screens/Place.svelte";
  import Style from "$lib/screens/Style.svelte";
  import { api, onMachineEvent } from "$lib/api";
  import { work } from "$lib/work.svelte";

  // Why Next cannot be pressed yet, if it cannot.
  const waiting = $derived.by(() => {
    switch (work.step) {
      case "Style":
      case "Appearance":
        return work.prepared ? null : "The preview is still being made.";
      case "Material":
        if (!work.prepared) return "The preview is still being made.";
        return work.module ? null : "Say which laser is on your engraver first.";
      case "Place":
        if (!work.ready) return "The engraver has to be connected and ready first.";
        if (work.tracing) return "Wait for the laser head to finish.";
        return work.misfit ? "Move the laser head so the picture fits first." : null;
      case "Check":
        return work.misfit ?? (work.ready ? null : "The engraver has to be connected and ready first.");
      default:
        return null;
    }
  });

  onMount(() => {
    api.listMaterials().then((list) => (work.materials = list)).catch(work.say);
    const stopListening = onMachineEvent(work.onEvent);
    const stopDrops = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "drop" && event.payload.paths.length > 0) work.usePicture(event.payload.paths[0]);
    });
    // A picture or project opened from outside while the program is running.
    const stopOpening = listen<string>("open-file", () => {
      api.startupPicture().then((path) => {
        if (path) work.usePicture(path);
      });
    });
    api.canSketch().then((yes) => (work.sketchAvailable = yes));
    api.canRemoveBackground().then((yes) => (work.canCutOut = yes));
    api.startupPicture().then((path) => {
      if (path) work.usePicture(path);
    });
    const searching = setInterval(() => work.lookForEngraver(), 2000);
    work.lookForEngraver();
    return () => {
      clearInterval(searching);
      stopListening.then((stop) => stop());
      stopDrops.then((stop) => stop());
      stopOpening.then((stop) => stop());
    };
  });
</script>

<div class="app">
  <header>
    <h1><img src={logo} alt="Photon Finish" /></h1>
    <StepsBar />
    <p class={["link", { on: work.link === "connected" }]}>
      {#if work.link === "connected"}
        {work.practice ? "Practice mode" : "Engraver connected"}
      {:else if work.link === "connecting"}
        Connecting…
      {:else}
        Engraver not connected
      {/if}
    </p>
  </header>

  {#if work.notice}
    <div class="notice" role="alert">
      <p>{work.notice}</p>
      <button class="quiet" onclick={() => (work.notice = null)}>OK</button>
    </div>
  {/if}

  <main>
    {#if work.showEngraver}
      <Engraver />
    {:else if work.step === "Pick"}
      <Pick />
    {:else if work.step === "Style"}
      <Style />
    {:else if work.step === "Appearance"}
      <Appearance />
    {:else if work.step === "Material"}
      <Material />
    {:else if work.step === "Place"}
      <Place />
    {:else if work.step === "Check"}
      <Check />
    {:else if work.step === "Burn"}
      <Burn />
    {/if}
  </main>

  <footer>
    {#if work.showEngraver}
      <button class="big" onclick={() => (work.showEngraver = false)}>Back</button>
    {:else if work.step !== "Pick" && !work.burning}
      <button class="big" onclick={() => work.back()} disabled={work.tracing}>Back</button>
    {/if}
    <span class="spacer"></span>
    {#if !work.showEngraver && work.step !== "Pick" && work.step !== "Burn"}
      {#if waiting}<span class="hint">{waiting}</span>{/if}
      <button class="big primary" onclick={() => work.next()} disabled={!!waiting}>Next</button>
    {/if}
  </footer>
</div>
