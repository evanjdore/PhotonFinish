// The piece of work in hand: the picture, every choice made about it, the engraver,
// and which screen is showing. The screens read and change this; none keeps choices
// of its own, so moving between them loses nothing.

import { open, save } from "@tauri-apps/plugin-dialog";
import { api, sentence, usualAppearance } from "./api";
import type { Advanced, Appearance, Burned, CardKind, Job, MachineEvent, Material, Module, Piece, Prepared, Snapshot, Square, Style } from "./api";

export const STEPS = ["Pick", "Style", "Appearance", "Material", "Place", "Check", "Burn"] as const;
export type Step = (typeof STEPS)[number];
export type Unit = "cm" | "in";

export const PICTURE_TYPES = ["jpg", "jpeg", "png", "bmp", "gif", "webp"];
const MODULE_KEY = "photon-finish.module";
const BACKGROUND_KEY = "photon-finish.background";
const UNIT_KEY = "photon-finish.unit";
const AREA_KEY = "photon-finish.working-area";
const OWN_KEY = "photon-finish.own-settings";
/** A speed and power chosen from a test card. */
export interface OwnSetting {
  speedMmMin: number;
  powerPercent: number;
}
function recallOwn(): Record<string, OwnSetting> {
  try {
    return JSON.parse(localStorage.getItem(OWN_KEY) ?? "{}") ?? {};
  } catch {
    return {};
  }
}

export interface StyleChoice {
  id: Style;
  name: string;
  about: string;
}
const DESIGN_STYLES: StyleChoice[] = [
  { id: "bold", name: "Filled in", about: "Solid shapes, exactly as drawn. Best for most logos and lettering." },
  { id: "photo", name: "Shaded", about: "Keeps lighter and darker colors as soft shading." },
  { id: "outline", name: "Outline", about: "Follows the edges of each shape. Very quick to engrave." },
];
const ALL_STYLES: StyleChoice[] = [
  { id: "photo", name: "Photo", about: "Soft shading. Best for photographs." },
  { id: "sketch", name: "Sketch", about: "Turns a photograph into a pencil drawing." },
  { id: "bold", name: "Bold", about: "Solid black and white. Best for logos and writing." },
  { id: "outline", name: "Outline", about: "A few simple lines. Very quick to engrave." },
];
// Materials that have a photograph to show behind the preview; the rest use a plain color.
const TEXTURED = ["wood", "solid-wood", "bamboo", "leather", "fabric", "acrylic", "anodized", "steel", "glass", "ceramic"];

const isProject = (path: string) => path.toLowerCase().endsWith(".photon");
const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;
const withoutEnding = (name: string) => name.replace(/\.[^.]+$/, "");

/** A length in millimetres as it is shown: centimetres or inches, to one decimal. */
export function shown(mm: number, unit: Unit) {
  return (unit === "cm" ? mm / 10 : mm / 25.4).toFixed(1);
}

export function describeTime(minutes: number) {
  if (minutes < 1.5) return "about a minute";
  if (minutes < 90) return `about ${Math.round(minutes)} minutes`;
  const hours = Math.round((minutes / 60) * 2) / 2;
  return `about ${hours} hours`;
}

/** A piece in a few words: "7.6 cm circle", "10 × 15 cm rectangle". */
export function describePiece(piece: Piece, unit: Unit) {
  const tidy = (mm: number) => shown(mm, unit).replace(/\.0$/, "");
  const name = unit === "cm" ? "cm" : "inch";
  return piece.shape === "circle" ? `${tidy(piece.widthMm)} ${name} circle` : `${tidy(piece.widthMm)} × ${tidy(piece.heightMm)} ${name} ${piece.shape}`;
}

export function describeSize(p: { width_mm: number; height_mm: number }) {
  const tidy = (text: string) => text.replace(/\.0$/, "");
  return `${tidy(shown(p.width_mm, "cm"))} × ${tidy(shown(p.height_mm, "cm"))} cm  (${tidy(shown(p.width_mm, "in"))} × ${tidy(shown(p.height_mm, "in"))} inches)`;
}

class Work {
  step = $state<Step>("Pick");
  /** The furthest step reached with this picture, as a place in STEPS. */
  reached = $state(0);
  notice = $state<string | null>(null);
  showEngraver = $state(false);

  // The picture and the choices made about it.
  hasPicture = $state(false);
  pictureName = $state("");
  /** The picture's true height divided by its width. */
  aspect = $state(1);
  /** A ready-made design (an SVG or Silhouette Studio file) is engraved as drawn rather than interpreted. */
  isDesign = $state(false);
  /** A design of hairlines, which can only be followed, not filled in. */
  linesOnly = $state(false);
  style = $state<Style>("photo");
  appearance = $state<Appearance>({ ...usualAppearance });
  widthMm = $state(100);
  /** The piece being engraved, when its shape and size have been given. */
  piece = $state<Piece | null>(null);
  /** Set while a test card is being made in place of a picture. */
  testCard = $state<CardKind | null>(null);
  /** The test card's power and speed squares, for choosing the best one. */
  squares = $state<Square[]>([]);
  /** Speeds and powers chosen from test cards, by material and laser. */
  own = $state<Record<string, OwnSetting>>(recallOwn());
  unit = $state<Unit>(localStorage.getItem(UNIT_KEY) === "in" ? "in" : "cm");
  materials = $state<Material[]>([]);
  materialId = $state("wood");
  module = $state<Module | null>((localStorage.getItem(MODULE_KEY) as Module | null) ?? null);
  /** Engraver settings changed by hand; empty when all are as recommended. */
  advanced = $state<Advanced>({});
  prepared = $state<Prepared | null>(null);
  stylePreviews = $state<Record<Style, string | null>>({ photo: null, bold: null, outline: null, sketch: null });
  loading = $state(false);
  /** How the engraving should come out with the settings in use, for the Check step. */
  finished = $state<string | null>(null);
  /** Why the engraving does not fit where the laser head is, when it does not. */
  misfit = $state<string | null>(null);
  sketchAvailable = $state(false);
  canCutOut = $state(false);
  /** A photo of the person's own piece, if they chose one. */
  ownBackground = $state<string | null>(localStorage.getItem(BACKGROUND_KEY));
  loadingBackground = $state(false);

  // The saved project this work belongs to, if any.
  project = $state<{ path: string; name: string; history: Burned[] } | null>(null);
  note = $state("");
  /** A saved project asked for settings PhotonFinish would not recommend today. */
  recommendationChanged = $state(false);
  saved = $state(false);

  // The engraver.
  link = $state<"searching" | "connecting" | "connected">("searching");
  practice = $state(false);
  machine = $state<Snapshot | null>(null);
  outcome = $state<"finished" | "stopped" | "failed" | null>(null);
  goggles = $state(false);
  jogStep = $state(10);
  version = $state("");
  portName = $state("");
  /** A spot the person chose to measure positions from, in the engraver's own numbers. */
  setHome = $state<{ x: number; y: number } | null>(null);
  /** The head sent to a point on the picture's edge, and the picture's middle. */
  parked = $state<{ cx: number; cy: number; tx: number; ty: number; across: number; up: number; when: number } | null>(null);

  /** Where the head was when it began tracing the edge: the picture's middle meanwhile. */
  #tracingFrom: { x: number; y: number; when: number } | null = null;
  // Set when the engraver is finding its corner and should go on to the home spot.
  #homeAfterFinding = false;
  // Set when an engraving ends early and the head should go back to where it began.
  #shouldReturn = false;
  #elapsedSecs = 0;
  #queue: Promise<unknown> = Promise.resolve();
  #refreshTimer: ReturnType<typeof setTimeout> | undefined;
  #previewsTimer: ReturnType<typeof setTimeout> | undefined;

  /** The steps that apply: a test card has no look to choose. */
  get steps(): readonly Step[] {
    return this.testCard ? STEPS.filter((step) => step !== "Style" && step !== "Appearance") : STEPS;
  }
  /** The setting chosen from a test card for this material and laser, if there is one. */
  get ownSetting(): OwnSetting | null {
    return this.own[`${this.materialId}:${this.module ?? "5w"}`] ?? null;
  }
  /** Whether that setting is what will be used: speed or power changed by hand comes first. */
  get usingOwn() {
    return !!this.ownSetting && !this.testCard && this.advanced.speedMmMin == null && this.advanced.powerPercent == null;
  }
  /** The engraver settings in use: changes by hand, then a test card's choice, then as recommended. */
  get settings(): Advanced {
    const byHand = Object.fromEntries(Object.entries(this.advanced).filter(([, value]) => value != null));
    return this.usingOwn ? { ...this.ownSetting, ...byHand } : byHand;
  }
  /** Keep a speed and power for this material and laser, or forget them with null. */
  setOwn(setting: OwnSetting | null) {
    const key = `${this.materialId}:${this.module ?? "5w"}`;
    const own = { ...this.own };
    if (setting) own[key] = setting;
    else delete own[key];
    this.own = own;
    localStorage.setItem(OWN_KEY, JSON.stringify(own));
    if (!this.testCard) this.refresh();
  }
  /** Start on a test card for a material. */
  startTestCard() {
    if (this.burning || this.tracing) return;
    this.testCard = "full";
    this.prepared = null;
    this.squares = [];
    this.outcome = null;
    this.notice = null;
    this.showEngraver = false;
    this.step = "Material";
    this.reached = STEPS.indexOf("Material");
    this.refresh();
  }
  chooseCard(kind: CardKind) {
    this.testCard = kind;
    this.refresh();
  }
  /** Leave the test card for the picture chosen before it. */
  keepPicture() {
    this.testCard = null;
    this.prepared = null;
    this.reached = Math.max(this.reached, STEPS.indexOf("Style"));
    this.go("Style");
  }

  get styles() {
    return this.isDesign
      ? DESIGN_STYLES.filter((choice) => !this.linesOnly || choice.id === "outline")
      : ALL_STYLES.filter((choice) => choice.id !== "sketch" || this.sketchAvailable);
  }
  get styleName() {
    return this.styles.find((choice) => choice.id === this.style)?.name ?? "";
  }
  get material() {
    return this.materials.find((m) => m.id === this.materialId);
  }
  get texture() {
    return this.ownBackground ?? (TEXTURED.includes(this.materialId) ? `/textures/${this.materialId}.jpg` : null);
  }
  get job() {
    return this.machine?.job ?? null;
  }
  get burning() {
    return this.job?.kind === "burn";
  }
  get tracing() {
    return this.job?.kind === "frame";
  }
  get locked() {
    return this.machine?.state === "alarm";
  }
  /** The engraver is searching for its starting corner. */
  get finding() {
    return this.machine?.state === "home";
  }
  get lost() {
    return this.link === "connected" && (this.finding || !!this.machine?.needs_home);
  }
  get ready() {
    return this.link === "connected" && this.machine?.state === "idle" && !this.job && !this.lost;
  }
  get fraction() {
    const job = this.job;
    return job && job.total > 0 ? job.done / job.total : 0;
  }
  #areaRecalled = false;
  /** What a typed working area is remembered under: this engraver, as far as it can be told apart. */
  get #areaKey() {
    const reported = this.machine?.area?.reported;
    return reported ? `${AREA_KEY}:${this.version}:${reported[0]}x${reported[1]}` : null;
  }

  /** Once a real engraver has said how far it travels, use the size typed for it before. */
  #recallWorkingArea() {
    if (this.#areaRecalled || this.practice || !this.#areaKey) return;
    this.#areaRecalled = true;
    const [width, depth] = (localStorage.getItem(this.#areaKey) ?? "").split("x").map(Number);
    if (width > 0 && depth > 0) api.setWorkingArea(width, depth).then(() => this.refresh(), this.say);
  }

  /** Use a typed working area, or what the engraver reports when given nothing. */
  async setWorkingArea(widthMm: number | null, depthMm: number | null) {
    try {
      const key = this.#areaKey;
      await api.setWorkingArea(widthMm, depthMm);
      if (key && widthMm && depthMm) localStorage.setItem(key, `${widthMm}x${depthMm}`);
      else if (key) localStorage.removeItem(key);
      // Where the picture's middle was parked belongs to the old area.
      this.parked = null;
      await this.refresh();
      return true;
    } catch (error) {
      this.say(error);
      return false;
    }
  }

  /** Where the head is on the bed, each from 0 to 1, once the engraver knows. */
  get headAt() {
    const bed = this.machine?.bed;
    if (!this.machine || !bed) return null;
    return {
      across: (this.machine.x - bed.min_x) / (bed.max_x - bed.min_x),
      back: (this.machine.y - bed.min_y) / (bed.max_y - bed.min_y),
      widthMm: bed.max_x - bed.min_x,
      depthMm: bed.max_y - bed.min_y,
    };
  }
  /** Where positions are measured from, in the engraver's own numbers. */
  get origin() {
    return this.setHome ?? (this.machine?.bed ? { x: this.machine.bed.min_x, y: this.machine.bed.min_y } : { x: 0, y: 0 });
  }
  /** Where the head is, from the home that was set, else the front left corner. */
  get position() {
    if (!this.machine || this.link !== "connected" || this.machine.needs_home) return null;
    // Avoid showing "-0.0".
    const tidy = (value: number) => (Math.abs(value) < 0.05 ? 0 : value);
    return { x: tidy(this.machine.x - this.origin.x), y: tidy(this.machine.y - this.origin.y) };
  }
  /**
   * The middle of the picture on the engraver, and which of its nine points the head
   * is on. The middle is the head, unless the head was sent to the picture's edge.
   */
  get centre() {
    const machine = this.machine;
    if (!machine || this.link !== "connected" || machine.needs_home) return null;
    // While the head traces the edge, the picture stays where the trace began.
    const from = this.#tracingFrom;
    if (from && (this.tracing || Date.now() - from.when < 1500)) return { x: from.x, y: from.y, across: 0, up: 0, there: false };
    const parked = this.parked;
    if (parked) {
      const there = Math.hypot(machine.x - parked.tx, machine.y - parked.ty) < 0.1;
      if (there || machine.state === "jog" || Date.now() - parked.when < 800) {
        return { x: parked.cx, y: parked.cy, across: parked.across, up: parked.up, there };
      }
    }
    return { x: machine.x, y: machine.y, across: 0, up: 0, there: true };
  }
  /** The engraving's edge on the bed, each from 0 to 1, for the model of the engraver. */
  get outline() {
    const bed = this.machine?.bed;
    const centre = this.centre;
    if (!bed || !centre || !this.prepared) return null;
    const [wide, deep] = [bed.max_x - bed.min_x, bed.max_y - bed.min_y];
    return {
      across: (centre.x - bed.min_x) / wide,
      back: (centre.y - bed.min_y) / deep,
      width: this.prepared.width_mm / wide,
      depth: this.prepared.height_mm / deep,
    };
  }
  /** The faint dot is being kept on while the head is still. */
  dotOn = $state(false);
  #dotTimer: ReturnType<typeof setTimeout> | null = null;
  /** Keep the faint dot lit for lining up a piece, or put it out. It goes out by itself after two minutes. */
  async keepDot(on: boolean, gogglesOn = false) {
    if (this.#dotTimer) clearTimeout(this.#dotTimer);
    this.#dotTimer = null;
    if (!on && !this.dotOn) return;
    this.dotOn = false;
    try {
      await api.keepDot(on, gogglesOn);
      this.dotOn = on;
      if (on) this.#dotTimer = setTimeout(() => this.keepDot(false), 120_000);
    } catch (error) {
      if (on) this.say(error);
    }
  }

  /** The picture against the piece: whether it fits, and the room left at the tightest spot, mm. */
  get pieceFit() {
    const piece = this.testCard ? null : this.piece;
    const picture = this.prepared;
    if (!piece || !picture) return null;
    const [w, h] = [picture.width_mm, picture.height_mm];
    if (piece.shape === "rectangle") {
      const spare = Math.min(piece.widthMm - w, piece.heightMm - h) / 2;
      return { fits: spare >= -0.05, spareMm: spare };
    }
    // The picture's corners are what reach furthest toward a round edge.
    const reach = Math.hypot(w / piece.widthMm, h / piece.heightMm);
    const spare = piece.shape === "circle" ? (piece.widthMm - Math.hypot(w, h)) / 2 : null;
    return { fits: reach <= 1.0005, spareMm: spare };
  }
  /** The piece and the picture on it, for the previews: sizes as parts of the piece. */
  get onPiece() {
    const piece = this.testCard ? null : this.piece;
    const picture = this.prepared;
    if (!piece || !picture) return null;
    return { round: piece.shape !== "rectangle", ratio: piece.widthMm / piece.heightMm, wide: picture.width_mm / piece.widthMm, high: picture.height_mm / piece.heightMm };
  }
  /** The piece on the bed under the head, each from 0 to 1, for the model of the engraver. */
  get pieceOnBed() {
    const bed = this.machine?.bed;
    const centre = this.centre;
    const piece = this.testCard ? null : this.piece;
    if (!bed || !centre || !piece) return null;
    const [wide, deep] = [bed.max_x - bed.min_x, bed.max_y - bed.min_y];
    return {
      across: (centre.x - bed.min_x) / wide,
      back: (centre.y - bed.min_y) / deep,
      width: piece.widthMm / wide,
      depth: piece.heightMm / deep,
      round: piece.shape !== "rectangle",
      color: this.material?.swatch ?? "#d9b382",
    };
  }
  setPiece(piece: Piece | null) {
    this.piece = piece;
    this.saved = false;
  }
  /** Make the picture as large as sits on the piece, with a little room at the edge. */
  async fillPiece() {
    const piece = this.piece;
    if (!piece) return;
    const widest =
      piece.shape === "rectangle"
        ? Math.min(piece.widthMm, piece.heightMm / this.aspect)
        : 1 / Math.hypot(1 / piece.widthMm, this.aspect / piece.heightMm);
    try {
      const size = await api.sizeFrom("width", widest * 0.94, this.materialId, this.module ?? "5w", this.settings);
      this.widthMm = size.width_mm;
      this.saved = false;
      await this.refresh();
    } catch (error) {
      this.say(error);
    }
  }
  get condition() {
    if (this.link !== "connected") return this.link === "connecting" ? "Connecting…" : "Not connected";
    if (this.burning) return this.job?.paused ? "Engraving, paused" : "Engraving";
    if (this.job) return "Showing where the picture will go";
    if (this.finding) return "Finding its starting corner";
    if (this.machine?.needs_home) return "Needs to find its starting corner";
    if (this.locked) return "Locked";
    if (this.machine?.state === "jog" || this.machine?.state === "run") return "Moving";
    if (this.machine?.state === "idle") return "Ready";
    return "Busy";
  }
  get timeLeft() {
    if (!this.prepared) return "";
    const job = this.job;
    // Until enough has run to judge the pace, go by the estimate.
    if (!job || this.fraction < 0.03) return describeTime(this.prepared.minutes);
    return describeTime(((job.elapsed_secs / this.fraction) * (1 - this.fraction)) / 60);
  }
  /** Whether any engraver setting has been changed by hand. */
  get advancedChanged() {
    return Object.values(this.advanced).some((value) => value != null);
  }

  say = (error: unknown) => {
    this.notice = sentence(error);
  };

  /** Run something the engraver is asked to do, showing any problem as a sentence. */
  act = (action: () => Promise<unknown>) => () => {
    this.notice = null;
    action().catch(this.say);
  };

  // ---- Moving between screens ------------------------------------------------

  /** Why a step cannot be opened right now, or null when it can. */
  whyNot(to: Step): string | null {
    if (to === this.step) return null;
    if (this.burning) return "Wait for the engraving to finish, or press Stop first.";
    if (this.tracing) return "Wait for the laser head to finish showing where the picture will go.";
    const index = STEPS.indexOf(to);
    if (index === 0) return null;
    if (!this.hasPicture && !this.testCard) return "Choose a picture first.";
    if (this.testCard && !this.steps.includes(to)) return "A test card has no look to choose.";
    if (index > this.reached) return "Finish the steps before this one first.";
    if (index >= STEPS.indexOf("Place") && !this.module) return "Say which laser is on your engraver first, on the Material step.";
    if (index >= STEPS.indexOf("Check") && !this.ready) return "The engraver has to be connected and ready first. See the Place step.";
    if (to === "Burn" && this.misfit) return this.misfit;
    return null;
  }

  go(to: Step) {
    const reason = this.whyNot(to);
    if (reason) {
      this.notice = reason;
      return;
    }
    this.notice = null;
    this.showEngraver = false;
    // Everything is centred on the laser head, so it must not be left on an edge.
    if (this.step === "Place" && to !== "Place") this.backToMiddle();
    if (to === "Burn") this.outcome = null;
    this.step = to;
    this.reached = Math.max(this.reached, STEPS.indexOf(to));
    // Work the engraving out again, so every screen shows the choices as they stand.
    if (to !== "Pick" && to !== "Burn") this.refresh();
  }

  next() {
    const to = this.steps[this.steps.indexOf(this.step) + 1];
    if (!to) return;
    // Moving on is how a step becomes reached.
    this.reached = Math.max(this.reached, STEPS.indexOf(to));
    this.go(to);
  }

  back() {
    const to = this.steps[this.steps.indexOf(this.step) - 1];
    if (to) this.go(to);
  }

  // ---- The picture -----------------------------------------------------------

  async choosePicture() {
    const path = await open({ multiple: false, filters: [{ name: "Pictures", extensions: PICTURE_TYPES }] });
    if (typeof path === "string") await this.usePicture(path);
  }

  async chooseDesign() {
    const path = await open({ multiple: false, filters: [{ name: "Designs", extensions: ["svg", "studio3"] }] });
    if (typeof path === "string") await this.usePicture(path);
  }

  async chooseProject() {
    const path = await open({ multiple: false, filters: [{ name: "PhotonFinish projects", extensions: ["photon"] }] });
    if (typeof path === "string") await this.openProject(path);
  }

  /** Start on a picture, design or saved project from a file. */
  async usePicture(path: string) {
    if (this.burning || this.tracing) return;
    if (isProject(path)) return this.openProject(path);
    this.loading = true;
    this.notice = null;
    try {
      const opened = await api.loadPicture(path);
      this.testCard = null;
      // Each kind starts on the style that suits it best.
      if (opened.lines_only) this.style = "outline";
      else if (opened.design) this.style = "bold";
      else if (this.isDesign || this.style === "sketch") this.style = "photo";
      this.isDesign = opened.design;
      this.linesOnly = opened.lines_only;
      this.aspect = opened.aspect;
      this.pictureName = fileName(path);
      // A new picture starts with a clean slate for how it looks and is engraved.
      this.appearance = { ...usualAppearance };
      this.advanced = {};
      this.project = null;
      this.note = "";
      this.recommendationChanged = false;
      this.saved = false;
      this.hasPicture = true;
      this.prepared = null;
      this.stylePreviews = { photo: null, bold: null, outline: null, sketch: null };
      this.showEngraver = false;
      this.step = "Style";
      this.reached = STEPS.indexOf("Style");
      await this.refreshStylePreviews();
    } catch (error) {
      this.say(error);
    } finally {
      this.loading = false;
    }
  }

  /** The choices as they stand, as the engraving is worked out from them. */
  jobFor(style: Style = this.style): Job {
    const appearance = { ...this.appearance, removeBackground: this.appearance.removeBackground && this.canCutOut && !this.isDesign };
    return { style, widthMm: this.widthMm, material: this.materialId, module: this.module ?? "5w", appearance, advanced: this.settings };
  }

  /** One at a time, in the order asked: the last one worked out is the one engraved. */
  #prepare(job: Job): Promise<Prepared> {
    const result = this.#queue.then(() => api.prepare(job));
    this.#queue = result.catch(() => {});
    return result;
  }

  /** Every style side by side, so the choice is made by looking. */
  async refreshStylePreviews() {
    try {
      for (const each of this.styles.map((choice) => choice.id)) {
        const result = await this.#prepare(this.jobFor(each));
        this.stylePreviews[each] = result.preview;
      }
      await this.refresh();
    } catch (error) {
      this.say(error);
    }
  }

  /** Work the engraving out again for the choices as they stand. */
  async refresh() {
    if (this.testCard) return this.#refreshCard();
    if (!this.hasPicture) return;
    try {
      const prepared = await this.#prepare(this.jobFor());
      this.prepared = prepared;
      // The size asked for stands unless it had to change to fit.
      if (Math.abs(prepared.width_mm - this.widthMm) > 0.06) this.widthMm = prepared.width_mm;
      // The shape is that of what will be engraved: with the background taken out,
      // that is the subject alone.
      if (prepared.width_mm > 0) this.aspect = prepared.height_mm / prepared.width_mm;
      this.finished = null;
      if (this.step === "Check") this.finished = await this.#queue.then(() => api.finishedLook());
      await this.checkFit();
    } catch (error) {
      this.say(error);
    }
  }

  /** Make the test card again for the material, laser and size as they stand. */
  async #refreshCard() {
    const date = new Date().toLocaleDateString("en-US", { year: "numeric", month: "long", day: "numeric" });
    const [kind, material, module] = [this.testCard ?? "full", this.materialId, this.module ?? "5w"];
    try {
      const made = this.#queue.then(() => api.prepareTestCard(kind, material, module, date));
      this.#queue = made.catch(() => {});
      const card = await made;
      this.prepared = card.prepared;
      this.squares = card.squares;
      // The card's picture already shows how dark each part should come out.
      this.finished = card.prepared.preview;
      await this.checkFit();
    } catch (error) {
      this.prepared = null;
      this.say(error);
    }
  }

  refreshSoon = () => {
    clearTimeout(this.#refreshTimer);
    this.#refreshTimer = setTimeout(() => this.refresh(), 250);
  };

  refreshPreviewsSoon = () => {
    clearTimeout(this.#previewsTimer);
    this.#previewsTimer = setTimeout(() => this.refreshStylePreviews(), 200);
  };

  /** Ask whether the engraving fits on the engraver where the laser head is now. */
  async checkFit() {
    if (!this.ready || !this.prepared) {
      this.misfit = null;
      return;
    }
    try {
      await api.fits();
      this.misfit = null;
    } catch (error) {
      this.misfit = sentence(error);
    }
  }

  chooseStyle(next: Style) {
    this.style = next;
    this.refresh();
  }

  chooseModule(next: Module) {
    this.module = next;
    localStorage.setItem(MODULE_KEY, next);
    this.refresh();
  }

  chooseUnit(next: Unit) {
    this.unit = next;
    localStorage.setItem(UNIT_KEY, next);
  }

  /** Change one engraver setting by hand; null puts it back to recommended. */
  setAdvanced<Setting extends keyof Advanced>(setting: Setting, value: Advanced[Setting]) {
    this.advanced = { ...this.advanced, [setting]: value };
    this.recommendationChanged = false;
    this.refresh();
  }

  backToRecommended() {
    this.advanced = {};
    this.recommendationChanged = false;
    this.refresh();
  }

  async chooseBackground() {
    const path = await open({ multiple: false, filters: [{ name: "Pictures", extensions: PICTURE_TYPES }] });
    if (typeof path !== "string") return;
    this.loadingBackground = true;
    try {
      this.ownBackground = await api.loadBackground(path);
      // Remembering it is a nicety; if there is no room, it simply lasts until closing.
      try {
        localStorage.setItem(BACKGROUND_KEY, this.ownBackground);
      } catch {
        /* too large to keep */
      }
    } catch (error) {
      this.say(error);
    } finally {
      this.loadingBackground = false;
    }
  }

  clearBackground() {
    this.ownBackground = null;
    localStorage.removeItem(BACKGROUND_KEY);
    api.forgetBackground().catch(() => {});
  }

  // ---- Saved projects --------------------------------------------------------

  async saveProject() {
    const suggested = `${this.project?.name || withoutEnding(this.pictureName) || "My engraving"}.photon`;
    let path = await save({
      defaultPath: this.project?.path ?? suggested,
      filters: [{ name: "PhotonFinish project", extensions: ["photon"] }],
    });
    if (!path) return;
    if (!isProject(path)) path += ".photon";
    const name = withoutEnding(fileName(path));
    try {
      await api.saveProject(path, {
        name,
        note: this.note,
        choices: { style: this.style, widthMm: this.widthMm, material: this.materialId, module: this.module, appearance: { ...this.appearance }, piece: this.piece },
        advanced: this.advancedChanged ? { ...this.advanced } : null,
      });
      this.project = { path, name, history: this.project?.path === path ? this.project.history : [] };
      this.saved = true;
      this.notice = null;
    } catch (error) {
      this.say(error);
    }
  }

  async openProject(path: string) {
    if (this.burning || this.tracing) return;
    this.loading = true;
    this.notice = null;
    try {
      const opened = await api.openProject(path);
      this.testCard = null;
      this.isDesign = opened.picture.design;
      this.linesOnly = opened.picture.lines_only;
      this.aspect = opened.picture.aspect;
      this.pictureName = opened.pictureName;
      this.style = opened.choices.style;
      this.appearance = { ...usualAppearance, ...opened.choices.appearance };
      this.widthMm = opened.choices.widthMm;
      this.piece = opened.choices.piece ?? null;
      if (opened.choices.material && this.materials.some((m) => m.id === opened.choices.material)) this.materialId = opened.choices.material;
      if (opened.choices.module) this.module = opened.choices.module;
      this.advanced = Object.fromEntries(Object.entries(opened.advanced).filter(([, value]) => value != null)) as Advanced;
      this.recommendationChanged = opened.recommendationChanged;
      this.ownBackground = opened.background ?? this.ownBackground;
      this.project = { path, name: opened.name || withoutEnding(fileName(path)), history: opened.history };
      this.note = opened.note;
      this.saved = true;
      this.hasPicture = true;
      this.prepared = null;
      this.stylePreviews = { photo: null, bold: null, outline: null, sketch: null };
      this.showEngraver = false;
      this.outcome = null;
      // Everything up to the material is already chosen; the piece still has to be placed.
      const land: Step = this.module ? "Place" : "Material";
      this.step = land;
      this.reached = STEPS.indexOf(land);
      await this.refreshStylePreviews();
    } catch (error) {
      this.say(error);
    } finally {
      this.loading = false;
    }
  }

  // ---- The engraver ----------------------------------------------------------

  onEvent = (event: MachineEvent) => {
    switch (event.type) {
      case "connected":
        this.link = "connected";
        this.version = event.version;
        this.#areaRecalled = false;
        break;
      case "status": {
        const wasReady = this.ready;
        this.machine = {
          state: event.state,
          x: event.x,
          y: event.y,
          job: event.job,
          needs_home: event.needs_home,
          bed: event.bed,
          laser_on: event.laser_on,
          area: event.area,
        };
        this.#recallWorkingArea();
        if (event.job?.kind === "burn") this.#elapsedSecs = event.job.elapsed_secs;
        // Once the engraver has lost its place, positions measured from it mean nothing.
        if (event.needs_home) {
          this.setHome = null;
          this.parked = null;
        }
        // Wait until the engraver has settled before asking it to move again.
        if (this.#shouldReturn && event.state === "idle" && !event.job) {
          this.#shouldReturn = false;
          api.returnToStart().catch(this.say);
        }
        if (this.#homeAfterFinding && this.ready && this.homeSpot) {
          this.#homeAfterFinding = false;
          api.moveTo(this.homeSpot.x, this.homeSpot.y).catch(this.say);
        }
        // The head has stopped somewhere new: see whether the picture still fits there.
        if (!wasReady && this.ready && (this.step === "Place" || this.step === "Check")) this.checkFit();
        break;
      }
      case "job_finished":
        if (event.kind === "burn") {
          this.outcome = "finished";
          this.#noteBurn(true);
        }
        break;
      case "job_stopped":
        if (event.kind === "burn") {
          this.outcome = "stopped";
          this.#shouldReturn = true;
          this.#noteBurn(false);
        }
        break;
      case "job_failed":
        this.notice = event.message;
        if (event.kind === "burn") this.outcome = "failed";
        break;
      case "problem":
        this.notice = event.message;
        break;
      case "disconnected":
        this.notice = event.message;
        this.link = "searching";
        this.practice = false;
        this.machine = null;
        this.setHome = null;
        this.parked = null;
        break;
    }
  };

  /** Add a real engraving to the saved project's history. Practice runs are not kept. */
  #noteBurn(finished: boolean) {
    if (this.practice || !this.project || this.testCard) return;
    api.recordBurn(this.#elapsedSecs / 60, finished).catch(this.say);
  }

  /** While nothing is connected, keep looking for the engraver's USB port. */
  async lookForEngraver() {
    if (this.link !== "searching" || this.practice) return;
    const ports = await api.listPorts();
    const found = ports.find((port) => port.likely);
    if (!found || this.link !== "searching") return;
    this.link = "connecting";
    this.portName = found.path;
    try {
      await api.connect(found.path, false);
    } catch {
      this.link = "searching";
    }
  }

  async startPractice() {
    this.practice = true;
    this.link = "connecting";
    this.notice = null;
    try {
      await api.connect(null, true);
    } catch (error) {
      this.practice = false;
      this.link = "searching";
      this.say(error);
    }
  }

  /** The spot Home goes to: the one that was set, else the middle of the working area. */
  get homeSpot() {
    const bed = this.machine?.bed;
    return this.setHome ?? (bed ? { x: (bed.min_x + bed.max_x) / 2, y: (bed.min_y + bed.max_y) / 2 } : null);
  }

  // Moving the head by hand moves the picture's middle with it.
  /**
   * Send the laser head home. An engraver that does not know where its head is first
   * finds its starting corner, then goes on to the home spot.
   */
  home = () => {
    this.dotOn = false;
    this.parked = null;
    this.notice = null;
    if (this.lost || !this.homeSpot) {
      this.#homeAfterFinding = true;
      api.home().catch(this.say);
    } else {
      api.moveTo(this.homeSpot.x, this.homeSpot.y).catch(this.say);
    }
  };
  nudge = (dx: number, dy: number) => this.act(() => ((this.parked = null), api.jog(dx * this.jogStep, dy * this.jogStep)));
  moveTo = (x: number, y: number) => this.act(() => ((this.parked = null), api.moveTo(x, y)))();

  /** Send the head to a corner, an edge or the middle of the picture, laser off. */
  async showPoint(across: number, up: number) {
    const prepared = this.prepared;
    if (!prepared) return;
    this.notice = null;
    try {
      const point = await api.showPoint(across, up);
      this.parked = {
        cx: point.centre_x,
        cy: point.centre_y,
        tx: point.centre_x + (across * prepared.width_mm) / 2,
        ty: point.centre_y + (up * prepared.height_mm) / 2,
        across,
        up,
        when: Date.now(),
      };
    } catch (error) {
      this.say(error);
    }
  }

  /** If the head is on the picture's edge, bring it back to the picture's middle. */
  backToMiddle() {
    const centre = this.centre;
    if (centre && (centre.across !== 0 || centre.up !== 0)) this.showPoint(0, 0);
  }

  /** Trace the edge of the piece itself, so it can be slid into place under the head. */
  showPieceEdge(faintDot: boolean, gogglesOn: boolean) {
    const piece = this.piece;
    return piece ? this.showOutline(faintDot, gogglesOn, { ...piece }) : Promise.resolve();
  }

  /** Trace the edge of the picture, from its middle. */
  async showOutline(faintDot: boolean, gogglesOn: boolean, piece: Piece | null = null) {
    this.notice = null;
    // Tracing puts the standing dot out.
    if (this.#dotTimer) clearTimeout(this.#dotTimer);
    this.dotOn = false;
    try {
      const centre = this.centre;
      if (centre && (centre.across !== 0 || centre.up !== 0)) {
        await this.showPoint(0, 0);
        // Wait for the head to arrive before tracing from there.
        const started = Date.now();
        while (!(this.ready && this.centre?.there) || Date.now() - started < 400) {
          if (Date.now() - started > 20000) return;
          await new Promise((done) => setTimeout(done, 150));
        }
      }
      if (this.machine) this.#tracingFrom = { x: this.machine.x, y: this.machine.y, when: Date.now() };
      await (piece ? api.showPieceEdge(piece, faintDot, gogglesOn) : api.showOutline(faintDot, gogglesOn));
    } catch (error) {
      this.say(error);
    }
  }

  startBurn() {
    this.dotOn = false;
    this.outcome = null;
    this.notice = null;
    api.startBurn().catch(this.say);
  }

  startOver() {
    this.outcome = null;
    this.goggles = false;
    if (this.testCard) this.prepared = null;
    this.testCard = null;
    this.step = "Pick";
  }
}

export const work = new Work();
