// Everything the screens can ask the Rust core to do, with the shapes it answers in.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Style = "photo" | "bold" | "outline" | "sketch";
export type Module = "5w" | "10w";
export type JobKind = "frame" | "burn";
export type MachineState =
  | "connecting"
  | "idle"
  | "run"
  | "hold"
  | "jog"
  | "alarm"
  | "home"
  | "door"
  | "check"
  | "sleep";

export interface Material {
  id: string;
  name: string;
  swatch: string;
  note: string | null;
}

export interface Port {
  path: string;
  likely: boolean;
}

export interface JobProgress {
  kind: JobKind;
  done: number;
  total: number;
  elapsed_secs: number;
  paused: boolean;
}

export interface Snapshot {
  state: MachineState;
  x: number;
  y: number;
  job: JobProgress | null;
  /** The engraver has not yet found its starting corner, so it cannot be used. */
  needs_home: boolean;
  /** The area the head can reach, in the engraver's own millimetres, once it is known. */
  bed: { min_x: number; max_x: number; min_y: number; max_y: number } | null;
  /** The laser is burning right now. */
  laser_on: boolean;
  /** How far the head can travel, millimetres, once the engraver has said or someone typed it. */
  area: { width_mm: number; depth_mm: number; reported: [number, number] | null; typed: boolean } | null;
}

/** How the picture should look. Which of these matter depends on the style. */
export interface Appearance {
  /** Lighter (below zero) or darker, -2 to 2. Photo and Sketch. */
  darkness: number;
  /** Flatter or punchier, -2 to 2. Photo. */
  contrast: number;
  /** How much counts as black, -2 to 2. Bold. */
  cutoff: number;
  /** Fewer or more lines, -3 to 3. Outline. */
  lines: number;
  /** Lines shorter than this are left out, mm. Outline. */
  speckMm: number;
  /** Less or more detail in the drawing, -2 to 2 in whole steps. Sketch. */
  sketchDetail: number;
  removeBackground: boolean;
}

export const usualAppearance: Appearance = {
  darkness: 0,
  contrast: 0,
  cutoff: 0,
  lines: 0,
  speckMm: 2,
  sketchDetail: 0,
  removeBackground: false,
};

export type Sweep = "across" | "up-and-down";
export type Shading = "floyd-steinberg" | "stucki" | "jarvis" | "atkinson" | "ordered" | "threshold";

/** Engraver settings as used. */
export interface Resolved {
  speedMmMin: number;
  powerPercent: number;
  passes: number;
  lineMm: number;
  /** null: sized from the speed. */
  runUpMm: number | null;
  bothWays: boolean;
  sweep: Sweep;
  invert: boolean;
  shading: Shading;
}

/** Engraver settings changed by hand. Anything left out is as recommended. */
export type Advanced = { [Setting in keyof Resolved]?: Resolved[Setting] | null };

export interface Job {
  style: Style;
  widthMm: number;
  material: string;
  module: Module;
  appearance: Appearance;
  advanced: Advanced;
}

export interface Prepared {
  preview: string;
  width_mm: number;
  height_mm: number;
  minutes: number;
  max_width_mm: number;
  min_width_mm: number;
  resolved: Resolved;
  run_up_mm: number;
  recommended_speed_mm_min: number;
  recommended_power_percent: number;
}

/** One square of a test card: where it is on the card, each from 0 to 1, and how it was engraved. */
export interface Square {
  left: number;
  top: number;
  width: number;
  height: number;
  speed_mm_min: number;
  power_percent: number;
}
export type CardKind = "small" | "full";

export interface Sized {
  width_mm: number;
  height_mm: number;
  /** Set when the size asked for did not fit and the nearest that does was used. */
  corrected: "big" | "small" | null;
}

export interface PictureInfo {
  aspect: number;
  design: boolean;
  lines_only: boolean;
}

/** The piece being engraved: its shape and size. A circle has both sizes the same. */
export interface Piece {
  shape: "rectangle" | "circle" | "oval";
  widthMm: number;
  heightMm: number;
}

/** The choices kept in a saved project. */
export interface Choices {
  style: Style;
  widthMm: number;
  material: string | null;
  module: Module | null;
  appearance: Appearance;
  piece?: Piece | null;
}

export interface Burned {
  when: string;
  minutes: number;
  finished: boolean;
}

export interface Opened {
  name: string;
  note: string;
  pictureName: string;
  picture: PictureInfo;
  choices: Choices;
  advanced: Advanced;
  /** PhotonFinish would recommend different settings today than were saved. */
  recommendationChanged: boolean;
  background: string | null;
  history: Burned[];
}

export type MachineEvent =
  | { type: "connected"; version: string }
  | ({ type: "status" } & Snapshot)
  | { type: "job_finished"; kind: JobKind }
  | { type: "job_stopped"; kind: JobKind }
  | { type: "job_failed"; kind: JobKind; message: string }
  | { type: "problem"; message: string }
  | { type: "disconnected"; message: string };

export const api = {
  listPorts: () => invoke<Port[]>("list_ports"),
  listMaterials: () => invoke<Material[]>("list_materials"),
  connect: (port: string | null, practice: boolean) => invoke<void>("connect", { port, practice }),
  disconnect: () => invoke<void>("disconnect"),
  startupPicture: () => invoke<string | null>("startup_picture"),
  canSketch: () => invoke<boolean>("can_sketch"),
  canRemoveBackground: () => invoke<boolean>("can_remove_background"),
  loadPicture: (path: string) => invoke<PictureInfo>("load_picture", { path }),
  loadBackground: (path: string) => invoke<string>("load_background", { path }),
  forgetBackground: () => invoke<void>("forget_background"),
  prepare: (job: Job) => invoke<Prepared>("prepare", { job }),
  sizeFrom: (side: "width" | "height", typedMm: number, material: string, module: Module, advanced: Advanced) =>
    invoke<Sized>("size_from", { side, typedMm, material, module, advanced }),
  prepareTestCard: (kind: CardKind, material: string, module: Module, date: string) =>
    invoke<{ prepared: Prepared; squares: Square[] }>("prepare_test_card", { kind, material, module, date }),
  fits: () => invoke<void>("fits"),
  /** A picture of how the engraving should come out with the settings in use. */
  finishedLook: () => invoke<string>("finished_look"),
  /** Send the head to a corner, edge or the middle of the picture: each of -1, 0 or 1. */
  showPoint: (across: number, up: number) => invoke<{ centre_x: number; centre_y: number }>("show_point", { across, up }),
  saveProject: (path: string, saving: { name: string; note: string; choices: Choices; advanced: Advanced | null }) =>
    invoke<void>("save_project", { path, saving }),
  openProject: (path: string) => invoke<Opened>("open_project", { path }),
  recordBurn: (minutes: number, finished: boolean) => invoke<void>("record_burn", { minutes, finished }),
  jog: (dx: number, dy: number) => invoke<void>("jog", { dx, dy }),
  setWorkingArea: (widthMm: number | null, depthMm: number | null) => invoke<void>("set_working_area", { widthMm, depthMm }),
  jogCancel: () => invoke<void>("jog_cancel"),
  home: () => invoke<void>("home"),
  moveTo: (x: number, y: number) => invoke<void>("move_to", { x, y }),
  unlock: () => invoke<void>("unlock"),
  /** Trace the edge of the engraving. The faint dot needs goggles confirmed. */
  showOutline: (faintDot = false, gogglesOn = false) => invoke<void>("show_outline", { faintDot, gogglesOn }),
  /** Trace the edge of the piece itself, centred on the head. */
  showPieceEdge: (piece: Piece, faintDot = false, gogglesOn = false) => invoke<void>("show_piece_edge", { piece, faintDot, gogglesOn }),
  /** Keep the faint dot lit while the head is still, or put it out. Needs goggles confirmed. */
  keepDot: (on: boolean, gogglesOn = false) => invoke<void>("keep_dot", { on, gogglesOn }),
  startBurn: () => invoke<void>("start_burn"),
  returnToStart: () => invoke<void>("return_to_start"),
  pause: () => invoke<void>("pause"),
  resume: () => invoke<void>("resume"),
  stop: () => invoke<void>("stop"),
  machineLog: () => invoke<string[]>("machine_log"),
};

export function onMachineEvent(handler: (event: MachineEvent) => void) {
  return listen<MachineEvent>("machine", (message) => handler(message.payload));
}

/** Errors from the core are already sentences meant for the person. */
export function sentence(error: unknown): string {
  return typeof error === "string" ? error : "Something went wrong. Please try again.";
}
