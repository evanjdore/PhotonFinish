<script lang="ts">
  // A model of the engraver that moves as the real one does. The model is the Comgo Z1
  // drawn in CAD (static/models/comgo-z1.fbx), in millimetres with z pointing up, and
  // split into three groups: the head, the gantry beam it rides on, and the frame.
  import { onMount } from "svelte";
  import { work } from "./work.svelte";

  let {
    across = null,
    back = null,
    laserOn = false,
    outline = null,
  }: {
    /** The edge of the engraving on the bed: its middle and its size, each 0 to 1. */
    outline?: { across: number; back: number; width: number; depth: number } | null;
    /** How far across the bed the head is, 0 (left) to 1 (right); null if not known. */
    across?: number | null;
    /** How far back the head is, 0 (front) to 1 (back); null if not known. */
    back?: number | null;
    laserOn?: boolean;
  } = $props();

  // Where things are in the model (see CAD/make_views.py), millimetres.
  const WORK = 400;
  const WORK_X0 = 87.5;
  const WORK_Y0 = 77;
  /** Where the laser points with the parts as they were drawn. */
  const DRAWN = { x: 150, y: 275 };
  const HEAD = "Part11";
  const GANTRY = "Part21";
  const BEAM = "Laser";

  let holder: HTMLDivElement;
  let failed = $state(false);
  let loaded = $state(false);
  // Read by the drawing loop, which runs outside Svelte.
  let target: { across: number | null; back: number | null; laserOn: boolean; outline: typeof outline; wide: number; deep: number } = {
    across: null,
    back: null,
    laserOn: false,
    outline: null,
    wide: 1,
    deep: 1,
  };
  $effect(() => {
    // The model is the Comgo Z1, which is square. For an engraver that is not, it is
    // stretched to the shape of that engraver's working area, the longer side as drawn.
    const area = work.machine?.area;
    const longest = area ? Math.max(area.width_mm, area.depth_mm) : 1;
    target = { across, back, laserOn, outline, wide: area ? area.width_mm / longest : 1, deep: area ? area.depth_mm / longest : 1 };
  });

  onMount(() => {
    let stop = () => {};
    let gone = false;
    (async () => {
      const THREE = await import("three");
      const { FBXLoader } = await import("three/examples/jsm/loaders/FBXLoader.js");
      const { OrbitControls } = await import("three/examples/jsm/controls/OrbitControls.js");
      if (gone) return;

      const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
      renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
      holder.appendChild(renderer.domElement);

      const scene = new THREE.Scene();
      scene.add(new THREE.HemisphereLight(0xffffff, 0x8a8478, 2.2));
      const sun = new THREE.DirectionalLight(0xffffff, 2.0);
      sun.position.set(300, 700, 500);
      scene.add(sun);

      // The model is drawn with z up; the screen's "up" is y.
      const machine = new THREE.Group();
      machine.rotation.x = -Math.PI / 2;
      scene.add(machine);

      // The table, and the part of it the laser can reach.
      const table = new THREE.Mesh(
        new THREE.PlaneGeometry(6000, 6000),
        new THREE.MeshLambertMaterial({ color: 0xe9e2d6 }),
      );
      table.position.set(287.5, 287.5, -0.5);
      machine.add(table);
      const reach = new THREE.Mesh(
        new THREE.PlaneGeometry(WORK, WORK),
        new THREE.MeshLambertMaterial({ color: 0xd9b382 }),
      );
      reach.position.set(WORK_X0 + WORK / 2, WORK_Y0 + WORK / 2, 0);
      machine.add(reach);

      // The edge of the engraving, drawn on the bed as a unit square and sized to fit.
      const edge = new THREE.LineLoop(
        new THREE.BufferGeometry().setFromPoints([
          new THREE.Vector3(-0.5, -0.5, 0),
          new THREE.Vector3(0.5, -0.5, 0),
          new THREE.Vector3(0.5, 0.5, 0),
          new THREE.Vector3(-0.5, 0.5, 0),
        ]),
        new THREE.LineBasicMaterial({ color: 0xc2410c }),
      );
      const patch = new THREE.Mesh(
        new THREE.PlaneGeometry(1, 1),
        new THREE.MeshBasicMaterial({ color: 0xc2410c, transparent: true, opacity: 0.4 }),
      );
      edge.add(patch);
      edge.visible = false;
      machine.add(edge);

      // The glow where the beam lands.
      const spot = new THREE.Mesh(
        new THREE.CircleGeometry(5, 24),
        new THREE.MeshBasicMaterial({ color: 0x9fd4ff, transparent: true, opacity: 0.95 }),
      );
      spot.position.set(DRAWN.x, DRAWN.y, 0.6);
      const glow = new THREE.PointLight(0x4aa8ff, 0, 220, 1.6);
      glow.position.set(0, 0, 12);
      spot.add(glow);
      spot.visible = false;

      const camera = new THREE.PerspectiveCamera(32, 1, 10, 6000);
      const controls = new OrbitControls(camera, renderer.domElement);
      // Look at the middle of the engraver, from in front, above and to the right.
      const middle = new THREE.Vector3(287.5, 40, -287.5);
      const outlook = new THREE.Vector3(0.52, 0.5, 0.69).normalize();
      controls.target.copy(middle);
      controls.enableDamping = true;
      controls.enablePan = false;
      controls.minDistance = 500;
      controls.maxDistance = 2600;
      controls.maxPolarAngle = Math.PI / 2 - 0.08;

      let head: import("three").Object3D | undefined;
      let gantry: import("three").Object3D | undefined;
      let beam: import("three").Object3D | undefined;
      try {
        const model = await new FBXLoader().loadAsync("/models/comgo-z1.fbx");
        if (gone) return;
        machine.add(model);
        head = model.getObjectByName(HEAD);
        gantry = model.getObjectByName(GANTRY);
        beam = model.getObjectByName(BEAM);
        // The beam is the blue of a diode laser and gives its own light.
        beam?.traverse((part) => {
          const mesh = part as import("three").Mesh;
          if (mesh.isMesh) mesh.material = new THREE.MeshBasicMaterial({ color: 0x58b4ff });
        });
        if (beam) beam.visible = false;
        head?.add(spot);
        loaded = true;
      } catch {
        failed = true;
      }

      let placed = 0;
      const size = () => {
        const { clientWidth: w, clientHeight: h } = holder;
        if (w === 0 || h === 0) return;
        renderer.setSize(w, h, false);
        camera.aspect = w / h;
        camera.updateProjectionMatrix();
        // Stand far enough back to see the whole engraver, further in a narrow frame.
        if (!placed || Math.abs(w / h - placed) > 0.05) {
          placed = w / h;
          camera.position.copy(middle).addScaledVector(outlook, 1450 / Math.min(1, w / h));
        }
      };
      const watcher = new ResizeObserver(size);
      watcher.observe(holder);
      size();

      // Position reports arrive a few times a second; glide between them.
      const at = { x: 0, y: 0 };
      let first = true;
      let last = performance.now();
      let frame = 0;
      const paint = (now: number) => {
        const ease = Math.min(1, ((now - last) / 1000) * 9);
        last = now;
        if (target.across !== null && target.back !== null) {
          const want = {
            x: WORK_X0 + Math.min(1, Math.max(0, target.across)) * WORK - DRAWN.x,
            y: WORK_Y0 + Math.min(1, Math.max(0, target.back)) * WORK - DRAWN.y,
          };
          at.x = first ? want.x : at.x + (want.x - at.x) * ease;
          at.y = first ? want.y : at.y + (want.y - at.y) * ease;
          first = false;
        }
        // The head slides along the beam; the beam carries it front to back.
        if (head) head.position.set(at.x, at.y, 0);
        if (gantry) gantry.position.set(0, at.y, 0);
        // Keep the middle of the engraver where the camera looks while it changes shape.
        machine.scale.set(target.wide, target.deep, 1);
        machine.position.set(287.5 * (1 - target.wide), 0, -287.5 * (1 - target.deep));
        const shape = target.outline;
        edge.visible = !!shape;
        if (shape) {
          edge.position.set(WORK_X0 + shape.across * WORK, WORK_Y0 + shape.back * WORK, 0.5);
          edge.scale.set(Math.max(shape.width * WORK, 1), Math.max(shape.depth * WORK, 1), 1);
        }
        if (beam) beam.visible = target.laserOn;
        spot.visible = target.laserOn;
        // A slight flicker, as a burn has.
        glow.intensity = target.laserOn ? 5000 * (0.85 + 0.15 * Math.sin(now / 45)) : 0;
        controls.update();
        renderer.render(scene, camera);
      };
      const draw = (now: number) => {
        frame = requestAnimationFrame(draw);
        paint(now);
      };
      // Draw once straight away, then keep in step with the screen.
      paint(last);
      frame = requestAnimationFrame(draw);
      // Some windows stop sending frames while they are covered; keep the picture current anyway.
      const fallback = setInterval(() => {
        const now = performance.now();
        if (now - last > 400) paint(now);
      }, 500);

      stop = () => {
        cancelAnimationFrame(frame);
        clearInterval(fallback);
        watcher.disconnect();
        controls.dispose();
        renderer.dispose();
        renderer.domElement.remove();
      };
      if (gone) stop();
    })().catch(() => (failed = true));
    return () => {
      gone = true;
      stop();
    };
  });
</script>

<div class="machine" bind:this={holder} role="img" aria-label="A model of the engraver showing where the laser head is">
  {#if failed}
    <span class="note">The model of the engraver could not be shown.</span>
  {:else if !loaded}
    <span class="note">Loading…</span>
  {:else}
    <span class="tip">Drag to look around</span>
  {/if}
</div>

<style>
  .machine {
    position: relative;
    width: 100%;
    height: 100%;
    min-height: 0;
    border-radius: 14px;
    overflow: hidden;
    background: linear-gradient(#f6f1e8, #e6ddcf);
    box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.12);
  }
  .machine :global(canvas) {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
    cursor: grab;
  }
  .note,
  .tip {
    position: absolute;
    left: 0;
    right: 0;
    text-align: center;
    color: rgb(0 0 0 / 0.5);
    pointer-events: none;
    z-index: 1;
  }
  .note {
    top: 45%;
  }
  .tip {
    bottom: 0.5rem;
    font-size: 0.85rem;
  }
</style>
