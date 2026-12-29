<script lang="ts">
  import { api } from "../api";
  import type { Square } from "../api";
  import CardPicker from "../CardPicker.svelte";
  import Machine3D from "../Machine3D.svelte";
  import Preview from "../Preview.svelte";
  import { describeSize, describeTime, work } from "../work.svelte";

  // Watch the picture fill in, or watch the engraver.
  let watching = $state<"picture" | "engraver">("picture");
  // Rows fill in from the front when the laser sweeps side to side and is done once.
  // After a test card: the square pressed as the best one, and whether it was kept.
  let best = $state<Square | null>(null);
  let kept = $state(false);
  const picking = $derived(!!work.testCard && work.outcome === "finished" && !!work.prepared && work.squares.length > 0);
  const laser = $derived(work.module === "10w" ? "10 watt" : "5 watt");
  function keep() {
    if (!best) return;
    work.setOwn({ speedMmMin: best.speed_mm_min, powerPercent: best.power_percent });
    kept = true;
  }
  $effect(() => {
    if (!picking) {
      best = null;
      kept = false;
    }
  });
  const fills = $derived(work.style !== "outline" && work.prepared?.resolved.sweep === "across" && work.prepared.resolved.passes === 1);
</script>

<section class="split">
  <div class="watch">
    <div class="frame tall">
      {#if picking && work.prepared}
        <CardPicker image={work.prepared.preview} ratio={work.prepared.width_mm / work.prepared.height_mm} squares={work.squares} chosen={best} choose={(square) => { best = square; kept = false; }} />
      {:else if watching === "engraver"}
        <Machine3D across={work.headAt?.across ?? null} back={work.headAt?.back ?? null} laserOn={work.machine?.laser_on ?? false} />
      {:else}
        <!-- Shaded pictures are burned a row at a time from the bottom, so they can be
             shown filling in. An outline is drawn in no such order. -->
        <Preview
          image={work.prepared?.preview ?? null}
          swatch={work.material?.swatch}
          texture={work.texture}
          piece={work.onPiece}
          done={work.burning && fills ? work.fraction : null}
          label="Preview of the engraving"
        />
      {/if}
    </div>
    {#if !picking}
    <div class="chips centre-row" aria-label="What to watch">
      <button class={["chip", { chosen: watching === "picture" }]} aria-pressed={watching === "picture"} onclick={() => (watching = "picture")}>Watch the picture</button>
      <button class={["chip", { chosen: watching === "engraver" }]} aria-pressed={watching === "engraver"} onclick={() => (watching = "engraver")}>Watch the engraver</button>
    </div>
    {/if}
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
    {:else if picking}
      <h2>Which square looks best?</h2>
      <p>Let the card cool, then look at the squares. Find the one you like best and press the same square in the picture here.</p>
      <p class="hint">If several look alike, choose the lightest power or the fastest speed among them: it is quicker and gentler on the material.</p>
      {#if best}
        <p class="fact">Power {best.power_percent}% · speed {best.speed_mm_min} mm per minute</p>
        {#if kept}
          <p class="tip">Saved. {work.material?.name} with the {laser} laser will be engraved this way from now on. You can go back to the recommended settings on the Check step of any engraving.</p>
        {:else}
          <button class="big primary" onclick={keep}>Use this for {work.material?.name}</button>
        {/if}
      {:else if work.ownSetting}
        <p class="fact">In use now: power {work.ownSetting.powerPercent}% · speed {work.ownSetting.speedMmMin} mm per minute, from an earlier test card.</p>
      {/if}
      <div class="row">
        <button class={["big", { primary: kept }]} onclick={() => work.startOver()}>{kept ? "Done" : "Keep the settings as they are"}</button>
        <button class="big" onclick={() => { work.outcome = null; work.go("Material"); }}>Test another material</button>
      </div>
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
