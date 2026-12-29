<script lang="ts">
  // The engraver on its own: what it is doing, and moving its head by hand.
  import EngraverControls from "../EngraverControls.svelte";
  import Machine3D from "../Machine3D.svelte";
  import { work } from "../work.svelte";

  const headAt = $derived(work.headAt);
</script>

<section class="split">
  <div class="frame tall"><Machine3D across={headAt?.across ?? null} back={headAt?.back ?? null} laserOn={work.machine?.laser_on ?? false} /></div>
  <div class="panel">
    <h2>The engraver</h2>
    <dl class="facts">
      <dt>Right now</dt>
      <dd>{work.condition}</dd>
      {#if work.link === "connected"}
        <dt>Connected</dt>
        <dd>{work.practice ? "Practice mode, with no engraver" : `Through ${work.portName}`}{work.version ? ` · ${work.version}` : ""}</dd>
        <dt>Working area</dt>
        <dd>{headAt ? `${(headAt.widthMm / 10).toFixed(0)} × ${(headAt.depthMm / 10).toFixed(0)} cm (${(headAt.widthMm / 25.4).toFixed(1)} × ${(headAt.depthMm / 25.4).toFixed(1)} in)` : "Known after Home"}</dd>
        <dt>Position</dt>
        <dd class="numbers">{work.position ? `X ${work.position.x.toFixed(1)} mm · Y ${work.position.y.toFixed(1)} mm` : "Not known yet"}</dd>
        <dt></dt>
        <dd class="hint">Measured from {work.setHome ? "the home you set" : headAt ? "the front left corner" : "where it was switched on"}</dd>
        <dt>Laser</dt>
        <dd>{work.machine?.laser_on ? "On" : "Off"}</dd>
      {/if}
    </dl>
    {#if work.link !== "connected"}
      <p>Switch the engraver on and plug its USB cable into this computer. Photon Finish will find it by itself.</p>
      <button class="quiet" onclick={() => work.startPractice()}>Practice without the engraver</button>
    {:else}
      <EngraverControls />
    {/if}
  </div>
</section>
