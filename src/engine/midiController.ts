// language: TypeScript, file: src/engine/midiController.ts, target: WebMIDI Hardware Controller (Loupedeck / MIDI2LR / TourBox)

export type MidiTargetParam =
  | "exposure"
  | "contrast"
  | "temperature"
  | "tint"
  | "highlights"
  | "shadows"
  | "vibrance"
  | "saturation"
  | "clarity";

export interface MidiParamSpec {
  key: MidiTargetParam;
  label: string;
  min: number;
  max: number;
  defaultCc: number;
}

export const MIDI_PARAM_SPECS: MidiParamSpec[] = [
  { key: "exposure", label: "Exposure", min: -3.5, max: 3.5, defaultCc: 1 },
  { key: "contrast", label: "Contrast", min: -100, max: 100, defaultCc: 2 },
  { key: "temperature", label: "Temperature", min: -100, max: 100, defaultCc: 3 },
  { key: "tint", label: "Tint", min: -100, max: 100, defaultCc: 4 },
  { key: "highlights", label: "Highlights", min: -100, max: 100, defaultCc: 5 },
  { key: "shadows", label: "Shadows", min: -100, max: 100, defaultCc: 6 },
  { key: "vibrance", label: "Vibrance", min: -100, max: 100, defaultCc: 7 },
  { key: "saturation", label: "Saturation", min: -100, max: 100, defaultCc: 8 },
  { key: "clarity", label: "Clarity", min: -100, max: 100, defaultCc: 9 },
];

export interface MidiDeviceSummary {
  id: string;
  name: string;
  manufacturer: string;
  state: string;
}

export interface MidiStateSnapshot {
  supported: boolean;
  connected: boolean;
  devices: MidiDeviceSummary[];
  mappings: Record<MidiTargetParam, number>;
  learningTarget: MidiTargetParam | null;
  lastEventText: string | null;
  error: string | null;
}

type StateListener = (snap: MidiStateSnapshot) => void;
type ParamChangeListener = (param: MidiTargetParam, value: number) => void;
type ActionListener = (action: "undo" | "redo" | "pick" | "reject") => void;

interface MidiInputLike {
  id: string;
  name?: string;
  manufacturer?: string;
  state?: string;
  onmidimessage: ((ev: { data?: Uint8Array }) => void) | null;
}

interface MidiAccessLike {
  inputs: Map<string, MidiInputLike>;
  onstatechange: (() => void) | null;
}

export class StudioMidiController {
  private access: MidiAccessLike | null = null;
  private mappings: Record<MidiTargetParam, number>;
  private learningTarget: MidiTargetParam | null = null;
  private lastEventText: string | null = null;
  private error: string | null = null;
  private stateListeners = new Set<StateListener>();
  private paramListeners = new Set<ParamChangeListener>();
  private actionListeners = new Set<ActionListener>();

  constructor() {
    const initial = {} as Record<MidiTargetParam, number>;
    for (const s of MIDI_PARAM_SPECS) {
      initial[s.key] = s.defaultCc;
    }
    this.mappings = initial;
  }

  public isSupported(): boolean {
    return typeof navigator !== "undefined" && typeof (navigator as unknown as { requestMIDIAccess?: unknown }).requestMIDIAccess === "function";
  }

  public getSnapshot(): MidiStateSnapshot {
    const devices: MidiDeviceSummary[] = [];
    if (this.access) {
      for (const input of this.access.inputs.values()) {
        devices.push({
          id: input.id,
          name: input.name || "MIDI Input",
          manufacturer: input.manufacturer || "Generic",
          state: input.state || "connected",
        });
      }
    }
    return {
      supported: this.isSupported(),
      connected: Boolean(this.access),
      devices,
      mappings: { ...this.mappings },
      learningTarget: this.learningTarget,
      lastEventText: this.lastEventText,
      error: this.error,
    };
  }

  public subscribeState(fn: StateListener): () => void {
    this.stateListeners.add(fn);
    fn(this.getSnapshot());
    return () => this.stateListeners.delete(fn);
  }

  public subscribeParamChange(fn: ParamChangeListener): () => void {
    this.paramListeners.add(fn);
    return () => this.paramListeners.delete(fn);
  }

  public subscribeAction(fn: ActionListener): () => void {
    this.actionListeners.add(fn);
    return () => this.actionListeners.delete(fn);
  }

  private emitState(): void {
    const snap = this.getSnapshot();
    for (const fn of this.stateListeners) fn(snap);
  }

  public async connect(): Promise<void> {
    if (!this.isSupported()) {
      this.error = "WebMIDI không khả dụng trong WKWebView này (dùng Chrome/Edge hoặc MIDI bridge).";
      this.emitState();
      return;
    }
    try {
      const req = (navigator as unknown as { requestMIDIAccess: (opts?: { sysex?: boolean }) => Promise<MidiAccessLike> }).requestMIDIAccess;
      const access = await req.call(navigator, { sysex: false });
      this.access = access;
      this.error = null;
      this.bindInputs();
      access.onstatechange = () => {
        this.bindInputs();
        this.emitState();
      };
      this.emitState();
    } catch (e) {
      this.error = String(e);
      this.emitState();
    }
  }

  public startLearn(target: MidiTargetParam | null): void {
    this.learningTarget = target;
    this.emitState();
  }

  public setMapping(target: MidiTargetParam, cc: number): void {
    this.mappings[target] = Math.max(0, Math.min(127, Math.round(cc)));
    this.emitState();
  }

  public simulateCc(cc: number, rawVal: number): void {
    this.handleMessage(new Uint8Array([0xb0, cc & 0x7f, rawVal & 0x7f]));
  }

  private bindInputs(): void {
    if (!this.access) return;
    for (const input of this.access.inputs.values()) {
      input.onmidimessage = (ev) => {
        if (ev.data && ev.data.length >= 3) {
          this.handleMessage(ev.data);
        }
      };
    }
  }

  private handleMessage(data: Uint8Array): void {
    const status = data[0] & 0xf0;
    const d1 = data[1] & 0x7f;
    const d2 = data[2] & 0x7f;

    if (status === 0xb0) {
      // Control Change (knobs / faders)
      this.lastEventText = `CC #${d1} = ${d2}`;
      if (this.learningTarget) {
        this.mappings[this.learningTarget] = d1;
        this.learningTarget = null;
        this.emitState();
        return;
      }
      for (const spec of MIDI_PARAM_SPECS) {
        if (this.mappings[spec.key] === d1) {
          const norm = d2 / 127;
          const mapped = Number((spec.min + norm * (spec.max - spec.min)).toFixed(spec.key === "exposure" ? 2 : 0));
          for (const fn of this.paramListeners) fn(spec.key, mapped);
        }
      }
      this.emitState();
    } else if (status === 0x90 && d2 > 0) {
      // Note On hardware buttons (standard quick triage C3/D3/E3/F3)
      this.lastEventText = `Note #${d1} (vel ${d2})`;
      if (d1 === 48) this.actionListeners.forEach((f) => f("undo"));
      else if (d1 === 50) this.actionListeners.forEach((f) => f("redo"));
      else if (d1 === 52) this.actionListeners.forEach((f) => f("pick"));
      else if (d1 === 53) this.actionListeners.forEach((f) => f("reject"));
      this.emitState();
    }
  }
}

export const studioMidi = new StudioMidiController();
