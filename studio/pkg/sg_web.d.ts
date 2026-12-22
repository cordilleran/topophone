/* tslint:disable */
/* eslint-disable */

export class WasmSession {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * `source.add` with the staged arrays; the staging area is emptied either way.
     */
    add_source(params_json: string): string;
    /**
     * Applies one entry the bench relays (an op or an undo, with its `by`), in the bench's
     * order, so the page and the agent hold the same take.
     */
    apply_relayed(entry_json: string): string;
    /**
     * The bar sounding at `t` in the held score, or -1.
     */
    bar_at(t: number): number;
    /**
     * The transport's look-ahead: indices into the held score's notes, drone, texture and bars
     * that start in `[t0, t1)`, as JSON.
     */
    events(t0: number, t1: number): string;
    /**
     * Builds a plan's score and holds it for the transport (`events`, `bar_at`).
     */
    hold(plan: string): void;
    /**
     * Builds a take's Data only score (its made parts left out) and holds it for the transport,
     * so the indices the transport gives are into the score the player plays.
     */
    hold_plain(plan: string): void;
    constructor();
    /**
     * Replays an edit log file (`sg-edit-log/1`) on the open take, all or none: each entry as
     * its own `by`, checked against the file. Returns the counts as JSON.
     */
    replay(log_json: string): string;
    /**
     * Any command, as the CLI runs it. Returns the result as JSON text.
     */
    run(id: string, params_json: string): string;
    /**
     * Stages one array for the next `add_source` (copied once into wasm memory).
     */
    stage_f32(name: string, data: Float32Array): void;
    stage_f64(name: string, data: Float64Array): void;
}

/**
 * The software's version, for the page to show and to stamp on what it writes.
 */
export function version(): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_wasmsession_free: (a: number, b: number) => void;
    readonly version: () => [number, number];
    readonly wasmsession_add_source: (a: number, b: number, c: number) => [number, number, number, number];
    readonly wasmsession_apply_relayed: (a: number, b: number, c: number) => [number, number, number, number];
    readonly wasmsession_bar_at: (a: number, b: number) => number;
    readonly wasmsession_events: (a: number, b: number, c: number) => [number, number, number, number];
    readonly wasmsession_hold: (a: number, b: number, c: number) => [number, number];
    readonly wasmsession_hold_plain: (a: number, b: number, c: number) => [number, number];
    readonly wasmsession_new: () => number;
    readonly wasmsession_replay: (a: number, b: number, c: number) => [number, number, number, number];
    readonly wasmsession_run: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmsession_stage_f32: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly wasmsession_stage_f64: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
