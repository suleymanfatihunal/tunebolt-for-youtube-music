import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** `src-tauri/src/model/mod.rs` içindeki PlayerSnapshot ile aynı olmalı. */
export interface PlayerSnapshot {
  videoId: string | null;
  title: string | null;
  artist: string | null;
  artwork: string | null;
  playing: boolean;
  adPlaying: boolean;
  position: number;
  duration: number;
  volume: number;
  loggedIn: boolean;
}

export interface EngineHealth {
  ready: boolean;
  heartbeats: number;
  /** İki yaşam sinyali arasındaki en uzun süre (ms). */
  longestGapMs: number;
  /** Çalması gerekirken konumun ilerlemediği toplam süre (ms). */
  stalledMs: number;
}

export type PlayerCommand =
  | { kind: "play" }
  | { kind: "pause" }
  | { kind: "next" }
  | { kind: "previous" }
  | { kind: "seek"; seconds: number }
  | { kind: "setVolume"; volume: number }
  | { kind: "open"; videoId: string };

export const playerCommand = (command: PlayerCommand) => invoke<void>("player_command", { command });
export const setEngineVisible = (visible: boolean) => invoke<void>("set_engine_visible", { visible });
export const getSnapshot = () => invoke<PlayerSnapshot>("get_snapshot");
export const getHealth = () => invoke<EngineHealth>("get_health");
export const onSnapshot = (handler: (s: PlayerSnapshot) => void): Promise<UnlistenFn> =>
  listen<PlayerSnapshot>("player://snapshot", (e) => handler(e.payload));
