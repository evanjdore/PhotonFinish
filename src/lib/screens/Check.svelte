<script lang="ts">
  // Everything chosen, in one place, before the goggles go on. Nothing is changed
  // here except through the links back, and the engraver settings tucked at the bottom.
  import AdvancedSettings from "../AdvancedSettings.svelte";
  import Preview from "../Preview.svelte";
  import { usualAppearance } from "../api";
  import { describePiece, describeSize, describeTime, work } from "../work.svelte";

  const now = $derived(work.prepared?.resolved ?? null);
  /** What was changed on the Appearance step, in a few words each. */
  const tuned = $derived.by(() => {
    const look = work.appearance;
    const said: string[] = [];
    const style = work.style;
    if ((style === "photo" || style === "sketch") && look.darkness !== 0) said.push(look.darkness > 0 ? "darker" : "lighter");
    if (style === "photo" && look.contrast !== 0) said.push(look.contrast > 0 ? "stronger contrast" : "softer contrast");
    if (style === "bold" && look.cutoff !== 0) said.push(look.cutoff > 0 ? "more black" : "less black");
    if (style === "outline" && !work.isDesign) {
      if (look.lines !== 0) said.push(look.lines > 0 ? "more lines" : "fewer lines");
      if (look.speckMm !== usualAppearance.speckMm) said.push(look.speckMm === 0 ? "specks kept" : `specks under ${look.speckMm} mm left out`);
    }
    if (style === "sketch" && look.sketchDetail !== 0) said.push(look.sketchDetail > 0 ? "more detail" : "less detail");
    if (look.removeBackground && !work.isDesign) said.push("background removed");
    return said;
  });
</script>

<section class="split">
  <div class="stack">
    <div class="frame tall"><Preview image={work.finished ?? work.prepared?.preview ?? null} swatch={work.material?.swatch} texture={work.texture} piece={work.onPiece} label="Preview of the engraving" /></div>
    <p class="hint" style:text-align="center">{work.finished ? "About how it should look when finished, with these settings." : "Working out how it should look…"}</p>
    <p class="fact" style:text-align="center">{work.testCard ? "Test card" : `${work.pictureName}${work.project ? ` · saved as ${work.project.name}` : ""}`}</p>
  </div>
  <div class="panel">
    <h2>Check everything before you start</h2>
    {#if work.recommendationChanged}
      <p class="tip">
        This project was saved with engraver settings that differ from what PhotonFinish recommends today. It will engrave as it was saved.
        <button class="quiet" onclick={() => work.backToRecommended()}>Use today's recommended settings</button>
      </p>
    {/if}
    {#if work.testCard}
    <div class="summary">
      <div class="group">
        <p>
          Engraving: <strong>{work.testCard === "full" ? "Full test card" : "Small test card"}</strong>
          <small>Each square is engraved at the power above it and the speed beside it. Everything else on the card uses the recommended settings.</small>
        </p>
        <button class="quiet" onclick={() => work.go("Material")}>Change</button>
      </div>
      <div class="group">
        <p>Size: <strong>{work.prepared ? describeSize(work.prepared) : "…"}</strong><small>Use a spare bit of the material at least this big.</small></p>
      </div>
      <div class="group">
        <p>
          On: <strong>{work.material?.name}</strong> · {work.module === "10w" ? "10 watt" : "5 watt"} laser
          {#if work.material?.note}<small>{work.material.note}</small>{/if}
        </p>
        <button class="quiet" onclick={() => work.go("Material")}>Change</button>
      </div>
      <div class="group">
        <p>
          Where: centered on the laser head
          {#if work.misfit}
            <small class="bad">{work.misfit}</small>
          {:else}
            <small class="good">It fits on the engraver from here.</small>
          {/if}
        </p>
        <button class="quiet" onclick={() => work.go("Place")}>{work.misfit ? "Move it" : "Change"}</button>
      </div>
      <div class="group">
        <p>
          Takes <strong>{work.prepared ? describeTime(work.prepared.minutes) : "…"}</strong>
          <small>{work.practice ? "Practice mode: nothing will really be engraved." : "This will engrave for real."}</small>
        </p>
      </div>
    </div>
    {:else}
    <div class="summary">
      <div class="group">
        <p>Look: <strong>{work.styleName}</strong>{#if tuned.length}<small>{tuned.join(" · ")}</small>{/if}</p>
        <span><button class="quiet" onclick={() => work.go("Style")}>Change</button></span>
      </div>
      <div class="group">
        <p>Size: <strong>{work.prepared ? describeSize(work.prepared) : "…"}</strong></p>
        <button class="quiet" onclick={() => work.go("Appearance")}>Change</button>
      </div>
      <div class="group">
        <p>
          On: <strong>{work.material?.name}</strong> · {work.module === "10w" ? "10 watt" : "5 watt"} laser
          {#if work.material?.note}<small>{work.material.note}</small>{/if}
          {#if now}
            <small>
              Speed {now.speedMmMin} mm per minute · power {now.powerPercent}% · {now.passes === 1 ? "once over" : `${now.passes} times over`}
              {#if work.advancedChanged}<span class="changed">changed by hand</span>{/if}
              {#if work.usingOwn}<span class="changed">your own setting, from a test card</span>{/if}
            </small>
            {#if work.usingOwn}<small><button class="quiet" onclick={() => work.setOwn(null)}>Go back to the recommended settings</button></small>{/if}
          {/if}
        </p>
        <button class="quiet" onclick={() => work.go("Material")}>Change</button>
      </div>
      {#if work.piece}
        <div class="group">
          <p>
            Piece: <strong>{describePiece(work.piece, work.unit)}</strong>
            {#if work.pieceFit && !work.pieceFit.fits}<small class="bad">The picture is larger than your piece, so part of it would miss the piece.</small>{/if}
          </p>
          <button class="quiet" onclick={() => work.go("Material")}>Change</button>
        </div>
      {/if}
      <div class="group">
        <p>
          Where: centered on the laser head
          {#if work.misfit}
            <small class="bad">{work.misfit}</small>
          {:else}
            <small class="good">It fits on the engraver from here.</small>
          {/if}
        </p>
        <button class="quiet" onclick={() => work.go("Place")}>{work.misfit ? "Move it" : "Change"}</button>
      </div>
      <div class="group">
        <p>
          Takes <strong>{work.prepared ? describeTime(work.prepared.minutes) : "…"}</strong>
          <small>{work.practice ? "Practice mode: nothing will really be engraved." : "This will engrave for real."}</small>
        </p>
      </div>
    </div>
    <details class="advanced" ontoggle={(event) => event.currentTarget.open && event.currentTarget.scrollIntoView({ block: "start", behavior: "smooth" })}>
      <summary>Engraver settings{work.advancedChanged ? " (changed by hand)" : ""}</summary>
      <AdvancedSettings />
    </details>
    <div class="under">
      <button class="big" onclick={() => work.saveProject()}>Save this project</button>
      {#if work.saved && work.project}<span class="hint">Saved as {work.project.name}.</span>{/if}
    </div>
    <input class="note-box" type="text" placeholder="A note to yourself, saved with the project" bind:value={work.note} oninput={() => (work.saved = false)} aria-label="A note to yourself, saved with the project" />
    {/if}
  </div>
</section>
