<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import logo from "$lib/assets/logo.svg";
  import Preview from "$lib/Preview.svelte";
  import Machine3D from "$lib/Machine3D.svelte";
  import { api, onMachineEvent, sentence } from "$lib/api";
  import type { MachineEvent, Material, Module, Prepared, Snapshot, Style } from "$lib/api";

  const STEPS = ["Pick", "Style", "Material", "Place", "Burn"] as const;
  type Step = (typeof STEPS)[number];
  const PICTURE_TYPES = ["jpg", "jpeg", "png", "bmp", "gif", "webp"];
  const MODULE_KEY = "photon-finish.module";
  const BACKGROUND_KEY = "photon-finish.background";

  let step = $state<Step>("Pick");
  let notice = $state<string | null>(null);

  // The picture and the choices made about it.
  let hasPicture = $state(false);
  let style = $state<Style>("photo");
  // The Lighter / Darker slider, from -10 to 10: twenty-one stops, one every 5 in 100.
  let darkness = $state(0);
  let removeBackground = $state(false);
  let canCutOut = $state(false);
  let widthMm = $state(100);
  let materials = $state<Material[]>([]);
  let materialId = $state("wood");
  let module = $state<Module | null>((localStorage.getItem(MODULE_KEY) as Module | null) ?? null);
  let prepared = $state<Prepared | null>(null);
  let stylePreviews = $state<Record<Style, string | null>>({ photo: null, bold: null, outline: null, sketch: null });
  let loading = $state(false);

  // The engraver.
  let link = $state<"searching" | "connecting" | "connected">("searching");
  let practice = $state(false);
  let machine = $state<Snapshot | null>(null);
  let outcome = $state<"finished" | "stopped" | "failed" | null>(null);
  let goggles = $state(false);
  let jogStep = $state(10);

  // A ready-made design (an SVG file) is engraved as drawn rather than interpreted.
  let isDesign = $state(false);
  // A design of hairlines, which can only be followed, not filled in.
  let linesOnly = $state(false);
  const DESIGN_STYLES: { id: Style; name: string; about: string }[] = [
    { id: "bold", name: "Filled in", about: "Solid shapes, exactly as drawn. Best for most logos and lettering." },
    { id: "photo", name: "Shaded", about: "Keeps lighter and darker colors as soft shading." },
    { id: "outline", name: "Outline", about: "Follows the edges of each shape. Very quick to engrave." },
  ];
  const ALL_STYLES: { id: Style; name: string; about: string }[] = [
    { id: "photo", name: "Photo", about: "Soft shading. Best for photographs." },
    { id: "sketch", name: "Sketch", about: "Turns a photograph into a pencil drawing." },
    { id: "bold", name: "Bold", about: "Solid black and white. Best for logos and writing." },
    { id: "outline", name: "Outline", about: "A few simple lines. Very quick to engrave." },
  ];
  // Sketch needs its drawing model, which some copies of Photon Finish leave out.
  let sketchAvailable = $state(false);
  const STYLES = $derived(
    isDesign
      ? DESIGN_STYLES.filter((choice) => !linesOnly || choice.id === "outline")
      : ALL_STYLES.filter((choice) => choice.id !== "sketch" || sketchAvailable),
  );
  // Set when an engraving ends early and the head should go back to where it began.
  let shouldReturn = false;

  const material = $derived(materials.find((m) => m.id === materialId));
  // Materials that have a photograph to show behind the preview; the rest use a plain color.
  const TEXTURED = ["wood", "solid-wood", "bamboo", "leather", "fabric", "acrylic", "anodized", "steel", "glass", "ceramic"];
  // A photo of the person's own piece, if they chose one. It stays until they remove it.
  let ownBackground = $state<string | null>(localStorage.getItem(BACKGROUND_KEY));
  let loadingBackground = $state(false);
  const texture = $derived(ownBackground ?? (TEXTURED.includes(materialId) ? `/textures/${materialId}.jpg` : null));

  async function chooseBackground() {
    const path = await open({ multiple: false, filters: [{ name: "Pictures", extensions: PICTURE_TYPES }] });
    if (typeof path !== "string") return;
    loadingBackground = true;
    try {
      ownBackground = await api.loadBackground(path);
      // Remembering it is a nicety; if there is no room, it simply lasts until closing.
      try {
        localStorage.setItem(BACKGROUND_KEY, ownBackground);
      } catch {
        /* too large to keep */
      }
    } catch (error) {
      say(error);
    } finally {
      loadingBackground = false;
    }
  }

  function clearBackground() {
    ownBackground = null;
    localStorage.removeItem(BACKGROUND_KEY);
  }
  const job = $derived(machine?.job ?? null);
  const burning = $derived(job?.kind === "burn");
  const tracing = $derived(job?.kind === "frame");
  const locked = $derived(machine?.state === "alarm");
  // The engraver is searching for its starting corner, or still has to.
  const finding = $derived(machine?.state === "home");
  const lost = $derived(link === "connected" && (finding || !!machine?.needs_home));
  const ready = $derived(link === "connected" && machine?.state === "idle" && !job && !lost);
  // ---- The engraver's own page ------------------------------------------------
  let showEngraver = $state(false);
  // What the engraver's controller calls itself, and where it is plugged in.
  let version = $state("");
  let portName = $state("");
  // On the Burn screen: watch the picture fill in, or watch the engraver.
  let watching = $state<"picture" | "engraver">("picture");
  /** Where the head is on the bed, each from 0 to 1, once the engraver knows. */
  const headAt = $derived.by(() => {
    const bed = machine?.bed;
    if (!machine || !bed) return null;
    return {
      across: (machine.x - bed.min_x) / (bed.max_x - bed.min_x),
      back: (machine.y - bed.min_y) / (bed.max_y - bed.min_y),
      widthMm: bed.max_x - bed.min_x,
      depthMm: bed.max_y - bed.min_y,
    };
  });
  // A spot the person chose to measure positions from, in the engraver's own numbers.
  let setHome = $state<{ x: number; y: number } | null>(null);
  $effect(() => {
    // Once the engraver has lost its place those numbers mean nothing.
    if (link !== "connected" || machine?.needs_home) setHome = null;
  });
  /** Where the head is, from the home that was set, else the front left corner. */
  const position = $derived.by(() => {
    if (!machine || link !== "connected" || machine.needs_home) return null;
    const from = setHome ?? (machine.bed ? { x: machine.bed.min_x, y: machine.bed.min_y } : { x: 0, y: 0 });
    // Avoid showing "-0.0".
    const tidy = (value: number) => (Math.abs(value) < 0.05 ? 0 : value);
    return { x: tidy(machine.x - from.x), y: tidy(machine.y - from.y) };
  });
  /** Where positions are measured from, in the engraver's own numbers. */
  const origin = $derived(setHome ?? (machine?.bed ? { x: machine.bed.min_x, y: machine.bed.min_y } : { x: 0, y: 0 }));
  let goX = $state<number | null>(null);
  let goY = $state<number | null>(null);
  let goProblem = $state("");
  function goToTyped() {
    goProblem = "";
    const bed = machine?.bed;
    if (goX == null || goY == null || !Number.isFinite(goX) || !Number.isFinite(goY)) {
      goProblem = "Type a number in both boxes first.";
      return;
    }
    const x = origin.x + goX;
    const y = origin.y + goY;
    if (bed && (x < bed.min_x - 0.05 || x > bed.max_x + 0.05 || y < bed.min_y - 0.05 || y > bed.max_y + 0.05)) {
      const whole = (value: number) => Math.round(value * 10) / 10;
      goProblem = `Out of reach. X can be from ${whole(bed.min_x - origin.x)} to ${whole(bed.max_x - origin.x)}, and Y from ${whole(bed.min_y - origin.y)} to ${whole(bed.max_y - origin.y)}.`;
      return;
    }
    act(() => api.moveTo(x, y))();
  }
  function goToMiddle() {
    goProblem = "";
    const bed = machine?.bed;
    if (!bed) return;
    act(() => api.moveTo((bed.min_x + bed.max_x) / 2, (bed.min_y + bed.max_y) / 2))();
  }
  const condition = $derived.by(() => {
    if (link !== "connected") return link === "connecting" ? "Connecting…" : "Not connected";
    if (burning) return job?.paused ? "Engraving, paused" : "Engraving";
    if (job) return "Showing where the picture will go";
    if (finding) return "Finding its starting corner";
    if (machine?.needs_home) return "Needs to find its starting corner";
    if (locked) return "Locked";
    if (machine?.state === "jog" || machine?.state === "run") return "Moving";
    if (machine?.state === "idle") return "Ready";
    return "Busy";
  });

  const fraction = $derived(job && job.total > 0 ? job.done / job.total : 0);

  function say(error: unknown) {
    notice = sentence(error);
  }

  function describeSize(p: Prepared) {
    const cm = (mm: number) => (mm / 10).toFixed(1).replace(/\.0$/, "");
    const inches = (mm: number) => (mm / 25.4).toFixed(1).replace(/\.0$/, "");
    return `${cm(p.width_mm)} × ${cm(p.height_mm)} cm  (${inches(p.width_mm)} × ${inches(p.height_mm)} inches)`;
  }

  function describeTime(minutes: number) {
    if (minutes < 1.5) return "about a minute";
    if (minutes < 90) return `about ${Math.round(minutes)} minutes`;
    const hours = Math.round((minutes / 60) * 2) / 2;
    return `about ${hours} hours`;
  }

  const timeLeft = $derived.by(() => {
    if (!prepared) return "";
    // Until enough has run to judge the pace, go by the estimate.
    if (!job || fraction < 0.03) return describeTime(prepared.minutes);
    return describeTime((job.elapsed_secs / fraction) * (1 - fraction) / 60);
  });

  // ---- Picture -------------------------------------------------------------

  async function choosePicture() {
    const path = await open({ multiple: false, filters: [{ name: "Pictures", extensions: PICTURE_TYPES }] });
    if (typeof path === "string") await usePicture(path);
  }

  async function chooseDesign() {
    const path = await open({ multiple: false, filters: [{ name: "Designs", extensions: ["svg"] }] });
    if (typeof path === "string") await usePicture(path);
  }

  async function usePicture(path: string) {
    loading = true;
    notice = null;
    try {
      const opened = await api.loadPicture(path);
      // Each kind starts on the style that suits it best.
      if (opened.lines_only) style = "outline";
      else if (opened.design) style = "bold";
      else if (isDesign) style = "photo";
      isDesign = opened.design;
      linesOnly = opened.lines_only;
      removeBackground = false;
      hasPicture = true;
      prepared = null;
      stylePreviews = { photo: null, bold: null, outline: null, sketch: null };
      step = "Style";
      await refreshStylePreviews();
    } catch (error) {
      say(error);
    } finally {
      loading = false;
    }
  }

  function options(forStyle: Style = style) {
    return { style: forStyle, widthMm, material: materialId, module: module ?? "5w", darkness: darkness / 5, removeBackground: removeBackground && canCutOut && !isDesign };
  }

  /** Every style side by side, so the choice is made by looking. */
  async function refreshStylePreviews() {
    try {
      for (const each of STYLES.map((choice) => choice.id)) {
        const result = await api.prepare(options(each));
        stylePreviews[each] = result.preview;
      }
      await refresh();
    } catch (error) {
      say(error);
    }
  }

  /** Recalculate the engraving for the current choices. */
  async function refresh() {
    if (!hasPicture) return;
    try {
      prepared = await api.prepare(options());
      widthMm = Math.round(prepared.width_mm);
    } catch (error) {
      say(error);
    }
  }

  let refreshTimer: ReturnType<typeof setTimeout> | undefined;
  function refreshSoon() {
    clearTimeout(refreshTimer);
    refreshTimer = setTimeout(refresh, 250);
  }

  let previewsTimer: ReturnType<typeof setTimeout> | undefined;
  /** Redraw every style's preview shortly after the slider stops on a new step. */
  function refreshPreviewsSoon() {
    clearTimeout(previewsTimer);
    previewsTimer = setTimeout(refreshStylePreviews, 200);
  }

  function chooseStyle(next: Style) {
    style = next;
    refresh();
  }

  function chooseModule(next: Module) {
    module = next;
    localStorage.setItem(MODULE_KEY, next);
    refresh();
  }

  // ---- Engraver ------------------------------------------------------------

  function onEvent(event: MachineEvent) {
    switch (event.type) {
      case "connected":
        link = "connected";
        version = event.version;
        break;
      case "status":
        machine = {
          state: event.state,
          x: event.x,
          y: event.y,
          job: event.job,
          needs_home: event.needs_home,
          bed: event.bed,
          laser_on: event.laser_on,
        };
        // Wait until the engraver has settled before asking it to move again.
        if (shouldReturn && event.state === "idle" && !event.job) {
          shouldReturn = false;
          api.returnToStart().catch(say);
        }
        break;
      case "job_finished":
        if (event.kind === "burn") outcome = "finished";
        break;
      case "job_stopped":
        if (event.kind === "burn") {
          outcome = "stopped";
          shouldReturn = true;
        }
        break;
      case "job_failed":
        notice = event.message;
        if (event.kind === "burn") outcome = "failed";
        break;
      case "problem":
        notice = event.message;
        break;
      case "disconnected":
        notice = event.message;
        link = "searching";
        practice = false;
        machine = null;
        break;
    }
  }

  /** While nothing is connected, keep looking for the engraver's USB port. */
  async function lookForEngraver() {
    if (link !== "searching" || practice) return;
    const ports = await api.listPorts();
    const found = ports.find((port) => port.likely);
    if (!found || link !== "searching") return;
    link = "connecting";
    portName = found.path;
    try {
      await api.connect(found.path, false);
    } catch {
      link = "searching";
    }
  }

  async function startPractice() {
    practice = true;
    link = "connecting";
    notice = null;
    try {
      await api.connect(null, true);
    } catch (error) {
      practice = false;
      link = "searching";
      say(error);
    }
  }

  const act = (action: () => Promise<void>) => () => {
    notice = null;
    action().catch(say);
  };

  const nudge = (dx: number, dy: number) => act(() => api.jog(dx * jogStep, dy * jogStep));

  function startBurn() {
    outcome = null;
    notice = null;
    api.startBurn().catch(say);
  }

  function startOver() {
    outcome = null;
    goggles = false;
    step = "Pick";
  }

  function go(to: Step) {
    notice = null;
    if (to === "Burn") outcome = null;
    step = to;
  }

  onMount(() => {
    api.listMaterials().then((list) => (materials = list)).catch(say);
    const stopListening = onMachineEvent(onEvent);
    const stopDrops = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "drop" && event.payload.paths.length > 0 && !burning) {
        usePicture(event.payload.paths[0]);
      }
    });
    api.canSketch().then((yes) => (sketchAvailable = yes));
    api.canRemoveBackground().then((yes) => (canCutOut = yes));
    api.startupPicture().then((path) => {
      if (path) usePicture(path);
    });
    const searching = setInterval(lookForEngraver, 2000);
    lookForEngraver();
    return () => {
      clearInterval(searching);
      stopListening.then((stop) => stop());
      stopDrops.then((stop) => stop());
    };
  });
</script>

<div class="app">
  <header>
    <h1><img src={logo} alt="Photon Finish" /></h1>
    <ol class="steps" aria-label="Steps">
      {#each STEPS as name, index}
        <li class={{ current: name === step, done: STEPS.indexOf(step) > index }} aria-current={name === step ? "step" : undefined}>
          <span class="dot">{index + 1}</span>{name}
        </li>
      {/each}
    </ol>
    <p class={["link", { on: link === "connected" }]}>
      {#if link === "connected"}
        {practice ? "Practice mode" : "Engraver connected"}
      {:else if link === "connecting"}
        Connecting…
      {:else}
        Engraver not connected
      {/if}
    </p>
  </header>

  {#if notice}
    <div class="notice" role="alert">
      <p>{notice}</p>
      <button class="quiet" onclick={() => (notice = null)}>OK</button>
    </div>
  {/if}

  <main>
    {#if showEngraver}
      <section class="split">
        <div class="frame tall"><Machine3D across={headAt?.across ?? null} back={headAt?.back ?? null} laserOn={machine?.laser_on ?? false} /></div>
        <div class="panel">
          <h2>The engraver</h2>
          <dl class="facts">
            <dt>Right now</dt>
            <dd>{condition}</dd>
            {#if link === "connected"}
              <dt>Connected</dt>
              <dd>{practice ? "Practice mode, with no engraver" : `Through ${portName}`}{version ? ` · ${version}` : ""}</dd>
              <dt>Working area</dt>
              <dd>{headAt ? `${(headAt.widthMm / 10).toFixed(0)} × ${(headAt.depthMm / 10).toFixed(0)} cm (${(headAt.widthMm / 25.4).toFixed(1)} × ${(headAt.depthMm / 25.4).toFixed(1)} in)` : "Known after Home"}</dd>
              <dt>Position</dt>
              <dd class="numbers">{position ? `X ${position.x.toFixed(1)} mm · Y ${position.y.toFixed(1)} mm` : "Not known yet"}</dd>
              <dt></dt>
              <dd class="hint">Measured from {setHome ? "the home you set" : headAt ? "the front left corner" : "where it was switched on"}</dd>
              <dt>Laser</dt>
              <dd>{machine?.laser_on ? "On" : "Off"}</dd>
            {/if}
          </dl>
          {#if link !== "connected"}
            <p>Switch the engraver on and plug its USB cable into this computer. Photon Finish will find it by itself.</p>
            <button class="quiet" onclick={startPractice}>Practice without the engraver</button>
          {:else}
            <div class="row">
              <button class={["big", { primary: lost }]} onclick={act(api.home)} disabled={finding || !!job || (!ready && !lost)} title="Send the laser head to its starting corner">
                {finding ? "Homing…" : "Home"}
              </button>
              <button class="big" onclick={() => (setHome = machine ? { x: machine.x, y: machine.y } : null)} disabled={!ready} title="Measure positions from the spot the laser head is over now">Set home</button>
              <button class="big" onclick={act(() => api.moveTo(setHome!.x, setHome!.y))} disabled={!ready || !setHome} title="Send the laser head back to the home you set">Go to home</button>
            </div>
            {#if lost && !finding}
              <p class="tip">Press <strong>Home</strong> first. The engraver has to find its starting corner before it can be moved. The laser head will move by itself, with the laser off.</p>
            {:else if locked}
              <button class="big" onclick={act(api.unlock)}>Unlock the engraver</button>
            {/if}
            <div class="moves">
              <div class="pad small" aria-label="Move the laser head">
                <button class="arrow up" onclick={nudge(0, 1)} disabled={!ready} aria-label="Move back">▲</button>
                <button class="arrow left" onclick={nudge(-1, 0)} disabled={!ready} aria-label="Move left">◀</button>
                <button class="arrow right" onclick={nudge(1, 0)} disabled={!ready} aria-label="Move right">▶</button>
                <button class="arrow down" onclick={nudge(0, -1)} disabled={!ready} aria-label="Move forward">▼</button>
              </div>
              <form class="goto" onsubmit={(event) => { event.preventDefault(); goToTyped(); }}>
                <button type="button" class="big" onclick={goToMiddle} disabled={!ready || !machine?.bed} title="Send the laser head to the middle of the working area">Go to the middle</button>
                {#if goProblem}
                  <span class="hint problem" role="alert">{goProblem}</span>
                {:else}
                  <span class="hint">Or go to a position, in mm:</span>
                {/if}
                <div class="boxes">
                  <label>X <input type="number" step="any" inputmode="decimal" bind:value={goX} disabled={!ready} /></label>
                  <label>Y <input type="number" step="any" inputmode="decimal" bind:value={goY} disabled={!ready} /></label>
                  <button class="big" type="submit" disabled={!ready}>Go</button>
                </div>
              </form>
            </div>
            <div class="chips centre-row" aria-label="How far each press moves">
              {#each [{ mm: 1, name: "Tiny steps" }, { mm: 10, name: "Small steps" }, { mm: 50, name: "Big steps" }] as size}
                <button class={["chip", { chosen: jogStep === size.mm }]} aria-pressed={jogStep === size.mm} onclick={() => (jogStep = size.mm)}>{size.name}</button>
              {/each}
            </div>
          {/if}
        </div>
      </section>
    {:else if step === "Pick"}
      <section class="centre">
        <h2>What would you like to engrave?</h2>
        <div class="kinds">
          <div class="kind">
            <h3>A photo or picture</h3>
            <p>A photograph, drawing or scan. You choose how it should look.</p>
            <button class="big primary" onclick={choosePicture} disabled={loading}>
              {loading ? "Opening…" : "Choose a picture"}
            </button>
          </div>
          <div class="kind">
            <h3>A ready-made design</h3>
            <p>A logo or lettering saved as an SVG file. It is engraved exactly as drawn.</p>
            <button class="big primary" onclick={chooseDesign} disabled={loading}>
              {loading ? "Opening…" : "Choose a design"}
            </button>
          </div>
        </div>
        <p class="hint">Or drag a file from a folder and drop it anywhere on this window.</p>
        {#if hasPicture}
          <button class="quiet" onclick={() => go("Style")}>Keep the {isDesign ? "design" : "picture"} I already chose</button>
        {/if}
        <button class="big" onclick={() => (showEngraver = true)}>See and move the engraver</button>
      </section>
    {:else if step === "Style"}
      <section>
        <h2>How should it look?</h2>
        <div class="choices">
          {#each STYLES as choice (choice.id)}
            <button class={["card", { chosen: style === choice.id }]} onclick={() => chooseStyle(choice.id)} aria-pressed={style === choice.id}>
              <div class="frame"><Preview image={stylePreviews[choice.id]} swatch={material?.swatch} texture={texture} label={`${choice.name} style preview`} /></div>
              <strong>{choice.name}</strong>
              <span>{choice.about}</span>
            </button>
          {/each}
        </div>
        <!-- A design's own lines are what they are; there is nothing to make lighter. -->
        {#if !(isDesign && style === "outline")}
          <label class="slider">
            <span>Lighter</span>
            <input type="range" min="-10" max="10" step="1" bind:value={darkness} oninput={refreshPreviewsSoon} aria-label="Lighter or darker" />
            <span>Darker</span>
          </label>
        {/if}
        {#if !isDesign && canCutOut}
          <label class="tick">
            <input type="checkbox" bind:checked={removeBackground} onchange={refreshStylePreviews} />
            <span>
              Remove the background
              <small>Engraves only the main subject and leaves what is behind it blank.</small>
            </span>
          </label>
        {/if}
      </section>
    {:else if step === "Material"}
      <section class="split">
        <div class="frame tall"><Preview image={prepared?.preview ?? null} swatch={material?.swatch} texture={texture} label="Preview of the engraving" /></div>
        <div class="panel">
          <h2>What are you engraving on?</h2>
          <div class="chips">
            {#each materials as each}
              <button class={["chip", { chosen: materialId === each.id }]} aria-pressed={materialId === each.id} onclick={() => { materialId = each.id; refresh(); }}>
                <span class="swatch" style:background={each.swatch}></span>{each.name}
              </button>
            {/each}
          </div>
          {#if material?.note}<p class="tip">{material.note}</p>{/if}
          <div class="background">
            {#if ownBackground}
              <span class="hint">The preview is shown on your own photo.</span>
              <button class="quiet" onclick={chooseBackground} disabled={loadingBackground}>Change photo</button>
              <button class="quiet" onclick={clearBackground}>Remove it</button>
            {:else}
              <button class="quiet" onclick={chooseBackground} disabled={loadingBackground}>
                {loadingBackground ? "Opening…" : "Show the preview on a photo of my own piece"}
              </button>
            {/if}
          </div>

          <h3>How big?</h3>
          <input type="range" min="10" max={prepared?.max_width_mm ?? 380} step="5" bind:value={widthMm} oninput={refreshSoon} aria-label="Width of the engraving" />
          {#if prepared}
            <p class="fact">{describeSize(prepared)} · takes {describeTime(prepared.minutes)}</p>
          {/if}

          <h3>Which laser is on your engraver?</h3>
          <div class="chips">
            <button class={["chip", { chosen: module === "5w" }]} aria-pressed={module === "5w"} onclick={() => chooseModule("5w")}>5 watt</button>
            <button class={["chip", { chosen: module === "10w" }]} aria-pressed={module === "10w"} onclick={() => chooseModule("10w")}>10 watt</button>
            {#if !module}<span class="hint beside">Printed on the laser's label. You only need to say once.</span>{/if}
          </div>
        </div>
      </section>
    {:else if step === "Place"}
      <section class="split">
        <div class="frame tall"><Preview image={prepared?.preview ?? null} swatch={material?.swatch} texture={texture} label="Preview of the engraving" /></div>
        <div class="panel">
          {#if link !== "connected"}
            <h2>Connect the engraver</h2>
            <p>Switch the engraver on and plug its USB cable into this computer. Photon Finish will find it by itself.</p>
            <p class="hint">{link === "connecting" ? "Connecting…" : "Looking for the engraver…"}</p>
            <button class="quiet" onclick={startPractice}>Practice without the engraver</button>
          {:else if lost}
            <h2>The engraver needs to find its starting corner</h2>
            <p>It does this each time it is switched on, and after a problem, so that it knows where the laser head is and can keep your picture inside its frame.</p>
            <p><strong>The laser head will move by itself</strong> to one corner, with the laser switched off. Check that nothing is in its way.</p>
            <button class="big primary" onclick={act(api.home)} disabled={finding}>
              {finding ? "Finding the corner…" : "Get ready"}
            </button>
          {:else if locked}
            <h2>The engraver is locked</h2>
            <p>It locks itself for safety when it is switched on or after a problem. Check that nothing is in the way of the laser head.</p>
            <button class="big primary" onclick={act(api.unlock)}>Get ready</button>
          {:else}
            <h2>Put the laser over the middle of your piece</h2>
            <p>Use the arrows to move the laser head. The picture will be centered on the spot where the laser is.</p>
            <div class="pad" aria-label="Move the laser head">
              <button class="arrow up" onclick={nudge(0, 1)} disabled={!ready} aria-label="Move back">▲</button>
              <button class="arrow left" onclick={nudge(-1, 0)} disabled={!ready} aria-label="Move left">◀</button>
              <button class="arrow right" onclick={nudge(1, 0)} disabled={!ready} aria-label="Move right">▶</button>
              <button class="arrow down" onclick={nudge(0, -1)} disabled={!ready} aria-label="Move forward">▼</button>
            </div>
            <div class="chips centre-row" aria-label="How far each press moves">
              {#each [{ mm: 1, name: "Tiny steps" }, { mm: 10, name: "Small steps" }, { mm: 50, name: "Big steps" }] as size}
                <button class={["chip", { chosen: jogStep === size.mm }]} aria-pressed={jogStep === size.mm} onclick={() => (jogStep = size.mm)}>{size.name}</button>
              {/each}
            </div>
            <button class="big" onclick={act(api.showOutline)} disabled={!ready}>
              {tracing ? "Showing…" : "Show me where it will go"}
            </button>
            <p class="hint">The laser head traces the edge of the picture with the laser switched off.</p>
          {/if}
        </div>
      </section>
    {:else if step === "Burn"}
      <section class="split">
        <div class="watch">
          <div class="frame tall">
            {#if watching === "engraver"}
              <Machine3D across={headAt?.across ?? null} back={headAt?.back ?? null} laserOn={machine?.laser_on ?? false} />
            {:else}
              <!-- Shaded pictures are burned a row at a time from the bottom, so they can be
                   shown filling in. An outline is drawn in no such order. -->
              <Preview
                image={prepared?.preview ?? null}
                swatch={material?.swatch}
                texture={texture}
                done={burning && style !== "outline" ? fraction : null}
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
          {#if burning && job}
            <h2>{job.paused ? "Paused" : "Engraving…"}</h2>
            <progress value={fraction} max="1" aria-label="Progress"></progress>
            <p class="fact">{Math.round(fraction * 100)}% done · {timeLeft} left</p>
            <div class="row">
              {#if job.paused}
                <button class="big primary" onclick={act(api.resume)}>Resume</button>
              {:else}
                <button class="big" onclick={act(api.pause)}>Pause</button>
              {/if}
              <button class="big danger" onclick={act(api.stop)}>Stop</button>
            </div>
            <p class="hint">Stay with the engraver while it works.</p>
          {:else if outcome === "finished"}
            <h2>All done!</h2>
            <p>Let the piece cool for a moment before you pick it up.</p>
            <div class="row">
              <button class="big primary" onclick={startOver}>Engrave something else</button>
              <button class="big" onclick={() => { outcome = null; go("Place"); }}>Make another one</button>
            </div>
          {:else}
            <h2>{outcome === "stopped" ? "Stopped" : outcome === "failed" ? "It did not finish" : "Ready to engrave"}</h2>
            {#if outcome}
              <p>The laser is off{outcome === "stopped" ? " and the laser head is going back to the middle of the picture" : ""}. Starting again begins the picture from the beginning.</p>
            {:else if prepared}
              <p class="fact">{material?.name} · {describeSize(prepared)}</p>
              <p class="fact">Takes {describeTime(prepared.minutes)}.</p>
            {/if}
            <label class="check">
              <input type="checkbox" bind:checked={goggles} />
              <span>I am wearing the safety goggles, and I will stay with the engraver until it finishes.</span>
            </label>
            <button class="big primary" onclick={startBurn} disabled={!goggles || !ready}>
              {outcome ? "Start again" : "Start engraving"}
            </button>
            {#if link !== "connected"}<p class="hint">The engraver is not connected. Go back one step to connect it.</p>{/if}
          {/if}
        </div>
      </section>
    {/if}
  </main>

  <footer>
    {#if showEngraver}
      <button class="big" onclick={() => (showEngraver = false)}>Back</button>
    {:else if step !== "Pick" && !burning}
      <button class="big" onclick={() => go(STEPS[STEPS.indexOf(step) - 1])}>Back</button>
    {/if}
    <span class="spacer"></span>
    {#if showEngraver}
      <!-- Nothing to go on to from here. -->
    {:else if step === "Style"}
      <button class="big primary" onclick={() => go("Material")} disabled={!prepared}>Next</button>
    {:else if step === "Material"}
      <button class="big primary" onclick={() => go("Place")} disabled={!prepared || !module}>Next</button>
    {:else if step === "Place"}
      <button class="big primary" onclick={() => go("Burn")} disabled={!ready}>Next</button>
    {/if}
  </footer>
</div>

<style>
  :global(html) {
    font-family: system-ui, -apple-system, "Segoe UI", sans-serif;
    font-size: 18px;
    color: #2b2118;
    background: #faf6ef;
  }
  :global(body) {
    margin: 0;
    height: 100vh;
    overflow: hidden;
    user-select: none;
    -webkit-user-select: none;
  }
  .app {
    display: flex;
    flex-direction: column;
    height: 100vh;
  }

  header {
    display: flex;
    align-items: center;
    gap: 1.5rem;
    padding: 0.9rem 1.5rem;
    border-bottom: 1px solid #e6dccb;
    background: #fffdf9;
  }
  h1 {
    margin: 0;
    line-height: 0;
  }
  h1 img {
    height: 2.1rem;
  }
  .steps {
    display: flex;
    gap: 1.1rem;
    margin: 0 auto;
    padding: 0;
    list-style: none;
    color: #8a7a66;
  }
  .steps li {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
  .dot {
    display: grid;
    place-items: center;
    width: 1.7rem;
    height: 1.7rem;
    border-radius: 50%;
    background: #ece3d4;
    font-size: 0.85rem;
    font-weight: 600;
  }
  .steps .current {
    color: #2b2118;
    font-weight: 600;
  }
  .steps .current .dot {
    background: #c2410c;
    color: white;
  }
  .steps .done .dot {
    background: #d8c9b1;
    color: #2b2118;
  }
  .link {
    margin: 0;
    padding: 0.3rem 0.8rem;
    border-radius: 999px;
    background: #ece3d4;
    font-size: 0.85rem;
    color: #6b5d4b;
  }
  .link.on {
    background: #dcefd9;
    color: #22601f;
  }

  .notice {
    display: flex;
    align-items: center;
    gap: 1rem;
    margin: 1rem 1.5rem 0;
    padding: 0.8rem 1rem;
    border-radius: 12px;
    background: #fff1d6;
    border: 1px solid #e9c46a;
  }
  .notice p {
    margin: 0;
    flex: 1;
  }

  main {
    flex: 1;
    min-height: 0;
    padding: 1.5rem;
  }
  section {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 1rem;
    min-height: 0;
  }
  section.centre {
    align-items: center;
    justify-content: center;
    text-align: center;
  }
  .kinds {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 1.2rem;
    width: min(100%, 46rem);
  }
  .kind {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 1.4rem;
    border-radius: 16px;
    background: #fffdf9;
    border: 1px solid #e2d6c5;
  }
  .kind h3 {
    margin: 0;
    font-size: 1.2rem;
  }
  .kind p {
    margin: 0;
    flex: 1;
    color: #5c4f40;
  }
  .watch {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    min-height: 0;
  }
  .watch .frame {
    flex: 1;
  }
  .facts {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.35rem 1rem;
    margin: 0;
  }
  .facts dt {
    color: #7a6a57;
  }
  .facts dd {
    margin: 0;
    font-weight: 600;
  }
  .numbers {
    font-variant-numeric: tabular-nums;
  }
  .background {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 0.4rem;
  }
  .background .quiet {
    padding-left: 0;
  }
  section.split {
    display: grid;
    grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr);
    gap: 1.5rem;
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
    overflow-y: auto;
    padding-right: 0.25rem;
  }
  h2 {
    margin: 0;
    font-size: 1.6rem;
  }
  h3 {
    margin: 0.3rem 0 0;
    font-size: 1.05rem;
  }
  p {
    margin: 0;
    line-height: 1.45;
  }
  .hint {
    color: #7a6a57;
    font-size: 0.92rem;
  }
  .fact {
    font-size: 1.05rem;
  }
  .beside {
    align-self: center;
    flex: 1 1 10rem;
  }
  .tip {
    padding: 0.7rem 0.9rem;
    border-radius: 10px;
    background: #fff1d6;
  }

  button {
    font: inherit;
    color: inherit;
    cursor: pointer;
    border: 2px solid #cdbfa8;
    background: #fffdf9;
    border-radius: 12px;
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  button:focus-visible,
  input:focus-visible {
    outline: 3px solid #1d6fd6;
    outline-offset: 2px;
  }
  .big {
    min-height: 3.4rem;
    padding: 0 1.6rem;
    font-size: 1.1rem;
    font-weight: 600;
  }
  .primary {
    background: #c2410c;
    border-color: #c2410c;
    color: white;
  }
  .primary:not(:disabled):hover {
    background: #a8370a;
  }
  .danger {
    background: #b42318;
    border-color: #b42318;
    color: white;
  }
  .quiet {
    border: none;
    background: none;
    padding: 0.5rem 0.8rem;
    color: #9a3412;
    text-decoration: underline;
  }
  .row {
    display: flex;
    gap: 0.8rem;
    flex-wrap: wrap;
  }

  .choices {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    gap: 0.9rem;
  }
  .card {
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto auto;
    gap: 0.4rem;
    padding: 0.9rem;
    text-align: left;
    min-height: 0;
  }
  .card strong {
    font-size: 1.2rem;
  }
  .card span {
    color: #6b5d4b;
    font-size: 0.95rem;
  }
  .chosen {
    border-color: #c2410c;
    box-shadow: 0 0 0 3px rgb(194 65 12 / 0.25);
  }
  .frame {
    min-height: 0;
    height: 100%;
  }

  .slider {
    display: flex;
    align-items: center;
    gap: 0.9rem;
    align-self: center;
    width: min(28rem, 100%);
  }
  .tick {
    display: flex;
    align-items: center;
    gap: 0.7rem;
    align-self: center;
    font-weight: 600;
    cursor: pointer;
  }
  .tick input {
    width: 1.5rem;
    height: 1.5rem;
    accent-color: #c2410c;
  }
  .tick small {
    display: block;
    font-weight: 400;
    font-size: 0.88rem;
    color: #7a6a57;
  }
  input[type="range"] {
    flex: 1;
    width: 100%;
    height: 2rem;
    accent-color: #c2410c;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .centre-row {
    justify-content: center;
  }
  .chip {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 2.5rem;
    padding: 0 0.9rem;
  }
  .swatch {
    width: 1.2rem;
    height: 1.2rem;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.2);
  }

  .pad {
    display: grid;
    grid-template-areas: ". up ." "left . right" ". down .";
    grid-template-columns: repeat(3, 4.2rem);
    grid-template-rows: repeat(3, 4.2rem);
    gap: 0.4rem;
    justify-content: center;
    margin: 0.4rem 0;
  }
  .hint.problem {
    color: #b42318;
    font-weight: 600;
  }
  .moves {
    display: flex;
    align-items: center;
    gap: 1.4rem;
  }
  .goto {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    flex: 1;
    min-width: 0;
  }
  .boxes {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .boxes label {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 0.3rem;
    font-weight: 600;
  }
  .boxes input {
    flex: 1;
    width: 0;
    min-width: 0;
    height: 2.8rem;
    padding: 0 0.5rem;
    font: inherit;
    font-variant-numeric: tabular-nums;
    border: 1.5px solid #cdbfa9;
    border-radius: 0.6rem;
    background: #fffdf8;
  }
  .boxes .big {
    min-height: 2.8rem;
    padding: 0 1rem;
  }
  .pad.small {
    grid-template-columns: repeat(3, 2.8rem);
    grid-template-rows: repeat(3, 2.8rem);
    flex: none;
  }
  .arrow {
    font-size: 1.5rem;
  }
  .up { grid-area: up; }
  .left { grid-area: left; }
  .right { grid-area: right; }
  .down { grid-area: down; }

  progress {
    width: 100%;
    height: 1.4rem;
    accent-color: #c2410c;
  }
  .check {
    display: flex;
    gap: 0.8rem;
    align-items: flex-start;
    padding: 0.9rem;
    border-radius: 12px;
    background: #fffdf9;
    border: 2px solid #cdbfa8;
    line-height: 1.4;
  }
  .check input {
    width: 1.6rem;
    height: 1.6rem;
    flex: none;
    accent-color: #c2410c;
  }

  footer {
    display: flex;
    gap: 1rem;
    padding: 1rem 1.5rem;
    border-top: 1px solid #e6dccb;
    background: #fffdf9;
    min-height: 3.4rem;
  }
  .spacer {
    flex: 1;
  }
</style>
