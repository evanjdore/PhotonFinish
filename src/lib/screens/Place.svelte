<script lang="ts">
  // Putting the laser head over the middle of the piece, and checking where the
  // engraving will land before anything is burned.
  import { api } from "../api";
  import EngraverControls from "../EngraverControls.svelte";
  import Machine3D from "../Machine3D.svelte";
  import WorkingArea from "../WorkingArea.svelte";
  import { work } from "../work.svelte";

  // The faint dot is asked for afresh every time this screen is opened: neither it nor
  // its goggles tick is remembered or saved anywhere.
  let faintDot = $state(false);
  let dotGoggles = $state(false);

  const POINTS = [1, 0, -1].flatMap((up) => [-1, 0, 1].map((across) => ({ across, up })));
  const NAMES = { across: ["left", "middle", "right"], up: ["front", "middle", "back"] };
  const pointName = (across: number, up: number) =>
    across === 0 && up === 0 ? "The middle of the picture" : `The ${NAMES.up[up + 1]} ${NAMES.across[across + 1]} of the picture's edge`.replace("middle middle", "middle");
</script>

<section class="split">
  <div class="stack">
    <div class="frame tall">
      <Machine3D across={work.headAt?.across ?? null} back={work.headAt?.back ?? null} laserOn={work.machine?.laser_on ?? false} outline={work.outline} />
    </div>
    <p class="hint" style:text-align="center">
      {#if work.misfit}
        <span class="bad">{work.misfit}</span>
      {:else if work.position}
        <span class="numbers">X {work.position.x.toFixed(1)} mm · Y {work.position.y.toFixed(1)} mm</span> · the picture is centered on the laser head, inside the orange outline
      {/if}
    </p>
    {#if work.link === "connected" && work.machine?.area}
      <div class="hint" style:text-align="center">Working area: <WorkingArea /></div>
    {/if}
  </div>
  <div class="panel">
    {#if work.link !== "connected"}
      <h2>Connect the engraver</h2>
      <p>Switch the engraver on and plug its USB cable into this computer. Photon Finish will find it by itself.</p>
      <p class="hint">{work.link === "connecting" ? "Connecting…" : "Looking for the engraver…"}</p>
      <button class="quiet" onclick={() => work.startPractice()}>Practice without the engraver</button>
    {:else if work.lost}
      <h2>The engraver needs to find its starting corner</h2>
      <p>It does this each time it is switched on, and after a problem, so that it knows where the laser head is and can keep your picture inside its frame.</p>
      <p><strong>The laser head will move by itself</strong> to one corner, with the laser switched off. Check that nothing is in its way.</p>
      <button class="big primary" onclick={work.home} disabled={work.finding}>
        {work.finding ? "Finding the corner…" : "Get ready"}
      </button>
    {:else if work.locked}
      <h2>The engraver is locked</h2>
      <p>It locks itself for safety when it is switched on or after a problem. Check that nothing is in the way of the laser head.</p>
      <button class="big primary" onclick={work.act(api.unlock)}>Get ready</button>
    {:else}
      <h2>Put the laser over your piece</h2>
      <EngraverControls />
      <div class="where">
        <button class="big" onclick={() => work.showOutline(faintDot, dotGoggles)} disabled={!work.ready || (faintDot && !dotGoggles)} title="The laser head traces the edge of the picture">
          {work.tracing ? "Showing…" : "Show where it will engrave"}
        </button>
        <div class="points" role="group" aria-label="Send the laser head to a corner, an edge or the middle of the picture">
          {#each POINTS as point}
            <button
              class={{ chosen: work.centre?.across === point.across && work.centre?.up === point.up }}
              onclick={() => work.showPoint(point.across, point.up)}
              disabled={!work.ready}
              title={pointName(point.across, point.up)}
              aria-label={pointName(point.across, point.up)}
            ></button>
          {/each}
        </div>
      </div>
      <label class="tick left">
        <input type="checkbox" bind:checked={faintDot} onchange={() => (dotGoggles = false)} />
        <span>
          Show a faint dot
          <small>The laser will be on, very dimly, so you can see the edge on your piece.</small>
        </span>
      </label>
      {#if faintDot}
        <label class="check" {@attach (label) => label.scrollIntoView({ block: "end" })}>
          <input type="checkbox" bind:checked={dotGoggles} />
          <span>I am wearing the safety goggles. I understand the laser will be switched on, dimly, while it traces the edge.</span>
        </label>
      {/if}
    {/if}
  </div>
</section>
