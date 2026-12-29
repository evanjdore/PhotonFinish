<script lang="ts">
  // The engraver settings Photon Finish normally picks by itself. Only the settings
  // that apply to the chosen style are shown, and anything changed is marked.
  import type { Advanced, Resolved, Shading } from "./api";
  import { work } from "./work.svelte";

  const now = $derived(work.prepared?.resolved ?? null);
  // An outline is followed line by line: sweeps, spacing and shading do not come into it.
  const swept = $derived(work.style !== "outline");
  const shaded = $derived(work.style === "photo" || work.style === "sketch");
  const isChanged = (setting: keyof Advanced) => work.advanced[setting] != null;

  const SHADINGS: { id: Shading; name: string }[] = [
    { id: "floyd-steinberg", name: "Fine scatter" },
    { id: "stucki", name: "Smooth scatter" },
    { id: "jarvis", name: "Soft scatter" },
    { id: "atkinson", name: "Crisp scatter" },
    { id: "ordered", name: "Newsprint grid" },
    { id: "threshold", name: "No shading" },
  ];

  /** A typed number, kept within its limits; anything else leaves the setting alone. */
  function number(setting: "speedMmMin" | "powerPercent" | "passes" | "lineMm" | "runUpMm", low: number, high: number, whole = false) {
    return (event: Event) => {
      const box = event.currentTarget as HTMLInputElement;
      const value = Number(box.value);
      if (box.value.trim() === "" || !Number.isFinite(value)) {
        if (now) box.value = String(setting === "runUpMm" ? (now.runUpMm ?? work.prepared?.run_up_mm ?? 0) : now[setting]);
        return;
      }
      const kept = Math.min(high, Math.max(low, whole ? Math.round(value) : value));
      box.value = String(kept);
      work.setAdvanced(setting, kept);
    };
  }

  /** A choice that goes back to "recommended" when set to what is recommended. */
  function choose<Setting extends "bothWays" | "sweep" | "invert" | "shading">(setting: Setting, value: Resolved[Setting], usual: Resolved[Setting]) {
    work.setAdvanced(setting, value === usual ? null : value);
  }
</script>

{#snippet mark(setting: keyof Advanced)}
  {#if isChanged(setting)}<span class="changed">changed</span>{/if}
{/snippet}

{#if now && work.prepared}
  <div class="settings">
    <span>Speed, mm per minute {@render mark("speedMmMin")}<small class="hint"> Recommended for {work.material?.name}: {work.prepared.recommended_speed_mm_min}</small></span>
    <input type="number" min="100" max="6000" step="50" value={now.speedMmMin} onchange={number("speedMmMin", 100, 6000)} aria-label="Speed in millimeters per minute" />

    <span>Laser power, percent {@render mark("powerPercent")}<small class="hint"> Recommended: {work.prepared.recommended_power_percent}</small></span>
    <input type="number" min="1" max="100" step="1" value={now.powerPercent} onchange={number("powerPercent", 1, 100)} aria-label="Laser power in percent" />

    <span>Times over the whole picture {@render mark("passes")}</span>
    <input type="number" min="1" max="10" step="1" value={now.passes} onchange={number("passes", 1, 10, true)} aria-label="How many times to engrave the picture" />

    {#if swept}
      <span>Space between lines, mm {@render mark("lineMm")}</span>
      <input type="number" min="0.05" max="0.3" step="0.01" value={now.lineMm} onchange={number("lineMm", 0.05, 0.3)} aria-label="Space between lines in millimeters" />

      <span>Run-up past each edge, mm {@render mark("runUpMm")}</span>
      <span class="pair">
        <label class="hint"><input type="checkbox" checked={now.runUpMm == null} onchange={(event) => work.setAdvanced("runUpMm", event.currentTarget.checked ? null : Math.round(work.prepared!.run_up_mm * 10) / 10)} /> Automatic</label>
        <input type="number" min="0" max="10" step="0.5" value={Math.round((now.runUpMm ?? work.prepared.run_up_mm) * 10) / 10} disabled={now.runUpMm == null} onchange={number("runUpMm", 0, 10)} aria-label="Run-up past each edge in millimeters" />
      </span>

      <span>Engrave in both directions {@render mark("bothWays")}</span>
      <input type="checkbox" checked={now.bothWays} onchange={(event) => choose("bothWays", event.currentTarget.checked, true)} aria-label="Engrave in both directions" />

      <span>The laser sweeps {@render mark("sweep")}</span>
      <select value={now.sweep} onchange={(event) => choose("sweep", event.currentTarget.value as Resolved["sweep"], "across")} aria-label="Which way the laser sweeps">
        <option value="across">Side to side</option>
        <option value="up-and-down">Front to back</option>
      </select>

      <span>Swap light and dark {@render mark("invert")}</span>
      <input type="checkbox" checked={now.invert} onchange={(event) => choose("invert", event.currentTarget.checked, false)} aria-label="Swap light and dark" />
    {/if}

    {#if shaded}
      <span>How shading is made {@render mark("shading")}</span>
      <select value={now.shading} onchange={(event) => choose("shading", event.currentTarget.value as Shading, "floyd-steinberg")} aria-label="How shading is made">
        {#each SHADINGS as each}<option value={each.id}>{each.name}</option>{/each}
      </select>
    {/if}

    <div class="both under">
      <button class="big" onclick={() => work.backToRecommended()} disabled={!work.advancedChanged}>Back to recommended</button>
      <span class="hint">Takes {work.prepared.minutes < 1.5 ? "about a minute" : `about ${Math.round(work.prepared.minutes)} minutes`} with these settings.</span>
    </div>
  </div>
{/if}
