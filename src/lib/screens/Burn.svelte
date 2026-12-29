<script lang="ts">
  import { api } from "../api";
  import Machine3D from "../Machine3D.svelte";
  import Preview from "../Preview.svelte";
  import { describeSize, describeTime, work } from "../work.svelte";

  // Watch the picture fill in, or watch the engraver.
  let watching = $state<"picture" | "engraver">("picture");
  // Rows fill in from the front when the laser sweeps side to side and is done once.
  const fills = $derived(work.style !== "outline" && work.prepared?.resolved.sweep === "across" && work.prepared.resolved.passes === 1);
</script>

<section class="split">
  <div class="watch">
    <div class="frame tall">
      {#if watching === "engraver"}
        <Machine3D across={work.headAt?.across ?? null} back={work.headAt?.back ?? null} laserOn={work.machine?.laser_on ?? false} />
      {:else}
        <!-- Shaded pictures are burned a row at a time from the bottom, so they can be
             shown filling in. An outline is drawn in no such order. -->
        <Preview
          image={work.prepared?.preview ?? null}
          swatch={work.material?.swatch}
          texture={work.texture}
          done={work.burning && fills ? work.fraction : null}
          label="Preview of the engraving"
        />
      {/if}
    </div>
    <div class="chips centre-row" aria-label="What to watch">
      <button class={["chip", { chosen: watching === "picture" }]} aria-pressed={watching === "picture"} onclick={() => (watching = "picture")}>Watch the picture</button>
      <button class={["chip", { chosen: watching === "engraver" }]} aria-pressed={watching === "engraver"} onclick={() => (watching = "engraver")}>Watch the engraver</button>
    </div>
  </div>
  <div class="panel">
    {#if work.burning && work.job}
      <h2>{work.job.paused ? "Paused" : "Engraving…"}</h2>
      <progress value={work.fraction} max="1" aria-label="Progress"></progress>
      <p class="fact">{Math.round(work.fraction * 100)}% done · {work.timeLeft} left</p>
      <div class="row">
        {#if work.job.paused}
          <button class="big primary" onclick={work.act(api.resume)}>Resume</button>
        {:else}
          <button class="big" onclick={work.act(api.pause)}>Pause</button>
        {/if}
        <button class="big danger" onclick={work.act(api.stop)}>Stop</button>
      </div>
      <p class="hint">Stay with the engraver while it works.</p>
    {:else if work.outcome === "finished"}
      <h2>All done!</h2>
      <p>Let the piece cool for a moment before you pick it up.</p>
      <div class="row">
        <button class="big primary" onclick={() => work.startOver()}>Engrave something else</button>
        <button class="big" onclick={() => { work.outcome = null; work.go("Place"); }}>Make another one</button>
      </div>
      <div class="under">
        <button class="big" onclick={() => work.saveProject()}>Save this project</button>
        {#if work.saved && work.project}<span class="hint">Saved as {work.project.name}.</span>{/if}
      </div>
    {:else}
      <h2>{work.outcome === "stopped" ? "Stopped" : work.outcome === "failed" ? "It did not finish" : "Ready to engrave"}</h2>
      {#if work.outcome}
        <p>The laser is off{work.outcome === "stopped" ? " and the laser head is going back to the middle of the picture" : ""}. Starting again begins the picture from the beginning.</p>
      {:else if work.prepared}
        <p class="fact">{work.material?.name} · {describeSize(work.prepared)}</p>
        <p class="fact">Takes {describeTime(work.prepared.minutes)}.</p>
      {/if}
      <label class="check">
        <input type="checkbox" bind:checked={work.goggles} />
        <span>I am wearing the safety goggles, and I will stay with the engraver until it finishes.</span>
      </label>
      <button class="big primary" onclick={() => work.startBurn()} disabled={!work.goggles || !work.ready}>
        {work.outcome ? "Start again" : "Start engraving"}
      </button>
      {#if work.link !== "connected"}<p class="hint">The engraver is not connected. Go back to Place to connect it.</p>{/if}
    {/if}
  </div>
</section>
