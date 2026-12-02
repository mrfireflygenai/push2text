export interface ReplacementRuleDto {
  pattern: string;
  replacement: string;
  case_sensitive: boolean;
}

export interface AppSettings {
  shortcut: string;
  mode: "push_to_talk" | "toggle" | string;
  device_id: string;
  intra_op_threads: number;
  restore_clipboard: boolean;
  restore_delay_ms: number;
  copy_only: boolean;
  allow_multiline: boolean;
  append_trailing_space: boolean;
  play_sounds: boolean;
  autostart: boolean;
  save_history: boolean;
  model_dir: string;
  vad_model_path: string;
  ort_dylib_path: string;
  replacements: ReplacementRuleDto[];
}

export interface AudioDeviceDto {
  id: string;
  name: string;
  is_default: boolean;
}

export interface HistoryEntry {
  id: number;
  timestamp_unix: number;
  text: string;
  audio_duration_ms: number;
  processing_ms: number;
  rtf: number;
}

export interface TranscriptionResultDto {
  text: string;
  audio_duration_ms: number;
  vad_ms: number;
  features_ms: number;
  infer_ms: number;
  processing_ms: number;
  rtf: number;
  chunks: number;
}

export interface DiagnosticCheck {
  id: string;
  label: string;
  status: "ok" | "warn" | "error" | string;
  detail: string;
}

export interface DiagnosticsReport {
  os: string;
  arch: string;
  display_server: string;
  network_isolated: boolean;
  checks: DiagnosticCheck[];
  report_text: string;
}

export interface OverlayStatePayload {
  status: "idle" | "recording" | "processing" | string;
  rms: number;
}
