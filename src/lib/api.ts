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
}

export interface Prepared {
  preview: string;
  width_mm: number;
  height_mm: number;
  minutes: number;
  max_width_mm: number;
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
  loadPicture: (path: string) => invoke<{ aspect: number; design: boolean; lines_only: boolean }>("load_picture", { path }),
  loadBackground: (path: string) => invoke<string>("load_background", { path }),
  prepare: (options: { style: Style; widthMm: number; material: string; module: Module; darkness: number; removeBackground: boolean }) =>
    invoke<Prepared>("prepare", options),
  jog: (dx: number, dy: number) => invoke<void>("jog", { dx, dy }),
  jogCancel: () => invoke<void>("jog_cancel"),
  home: () => invoke<void>("home"),
  moveTo: (x: number, y: number) => invoke<void>("move_to", { x, y }),
  unlock: () => invoke<void>("unlock"),
  showOutline: () => invoke<void>("show_outline"),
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
