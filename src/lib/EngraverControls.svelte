<script lang="ts">
  // Moving the laser head by hand: Home, a home of your own, arrows, a typed position
  // and the step size. Used wherever the head is moved, so it works the same everywhere.
  import { api } from "./api";
  import { work } from "./work.svelte";

  let goX = $state<number | null>(null);
  let goY = $state<number | null>(null);
  let goProblem = $state("");

  function goToTyped() {
    goProblem = "";
    const bed = work.machine?.bed;
    if (goX == null || goY == null || !Number.isFinite(goX) || !Number.isFinite(goY)) {
      goProblem = "Type a number in both boxes first.";
      return;
    }
    const origin = work.origin;
    const x = origin.x + goX;
    const y = origin.y + goY;
    if (bed && (x < bed.min_x - 0.05 || x > bed.max_x + 0.05 || y < bed.min_y - 0.05 || y > bed.max_y + 0.05)) {
      const whole = (value: number) => Math.round(value * 10) / 10;
      goProblem = `Out of reach. X can be from ${whole(bed.min_x - origin.x)} to ${whole(bed.max_x - origin.x)}, and Y from ${whole(bed.min_y - origin.y)} to ${whole(bed.max_y - origin.y)}.`;
      return;
    }
    work.moveTo(x, y);
  }

  function goToMiddle() {
    goProblem = "";
    const bed = work.machine?.bed;
    if (bed) work.moveTo((bed.min_x + bed.max_x) / 2, (bed.min_y + bed.max_y) / 2);
  }

  const STEP_SIZES = [
    { mm: 1, name: "Tiny steps" },
    { mm: 10, name: "Small steps" },
    { mm: 50, name: "Big steps" },
  ];
</script>

<div class="row">
  <button class={["big", { primary: work.lost }]} onclick={work.home} disabled={work.finding || !!work.job || (!work.ready && !work.lost)} title={work.setHome ? "Send the laser head to the home you set" : "Send the laser head to the middle of the working area"}>
    {work.finding ? "Homing…" : "Home"}
  </button>
  <button class="big" onclick={() => (work.setHome = work.machine ? { x: work.machine.x, y: work.machine.y } : null)} disabled={!work.ready} title="Make the spot the laser head is over now the place Home goes to">Set home</button>
  {#if work.setHome}
    <button class="quiet" onclick={() => (work.setHome = null)} title="Home goes to the middle of the working area again">Home is the middle again</button>
  {/if}
</div>
{#if work.lost && !work.finding}
  <p class="tip">Press <strong>Home</strong> first. The engraver has to find its starting corner before it can be moved. The laser head will move by itself, with the laser off, to the corner and then to the middle.</p>
{:else if work.locked}
  <button class="big" onclick={work.act(api.unlock)}>Unlock the engraver</button>
{/if}
<div class="moves">
  <div class="pad small" aria-label="Move the laser head">
    <button class="arrow up" onclick={work.nudge(0, 1)} disabled={!work.ready} aria-label="Move back">▲</button>
    <button class="arrow left" onclick={work.nudge(-1, 0)} disabled={!work.ready} aria-label="Move left">◀</button>
    <button class="arrow right" onclick={work.nudge(1, 0)} disabled={!work.ready} aria-label="Move right">▶</button>
    <button class="arrow down" onclick={work.nudge(0, -1)} disabled={!work.ready} aria-label="Move forward">▼</button>
  </div>
  <form class="goto" onsubmit={(event) => { event.preventDefault(); goToTyped(); }}>
    <button type="button" class="big" onclick={goToMiddle} disabled={!work.ready || !work.machine?.bed} title="Send the laser head to the middle of the working area">Go to the middle</button>
    {#if goProblem}
      <span class="hint problem" role="alert">{goProblem}</span>
    {:else}
      <span class="hint">Or go to a position, in mm:</span>
    {/if}
    <div class="boxes">
      <label>X <input type="number" step="any" inputmode="decimal" bind:value={goX} disabled={!work.ready} /></label>
      <label>Y <input type="number" step="any" inputmode="decimal" bind:value={goY} disabled={!work.ready} /></label>
      <button class="big" type="submit" disabled={!work.ready}>Go</button>
    </div>
  </form>
</div>
<div class="chips centre-row" aria-label="How far each press moves">
  {#each STEP_SIZES as size}
    <button class={["chip", { chosen: work.jogStep === size.mm }]} aria-pressed={work.jogStep === size.mm} onclick={() => (work.jogStep = size.mm)}>{size.name}</button>
  {/each}
</div>
