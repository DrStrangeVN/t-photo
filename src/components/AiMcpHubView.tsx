// language: TypeScript, file: src/components/AiMcpHubView.tsx, target: React 19
import React, { useEffect, useState } from "react";
import {
  Activity,
  Bot,
  Check,
  Copy,
  Cpu,
  Eye,
  HardDrive,
  Layers,
  Palette,
  PlugZap,
  RefreshCw,
  Send,
  ShieldCheck,
  Sliders,
  Sparkles,
  Terminal,
  Trash2,
  Wand2,
} from "lucide-react";
import { api } from "../engine/tauriApi";
import { MIDI_PARAM_SPECS, type MidiStateSnapshot, studioMidi } from "../engine/midiController";
import type {
  AiEditSuggestion,
  ImageAnalysis,
  LlmConfig,
  LlmDiscoveryResult,
  LlmTestResult,
  LocalAiMemoryStatus,
  McpHubInfo,
  MuseRemoteMcpPermission,
  MuseRemoteMcpStatus,
  StyleProfileSummary,
} from "../types/photo";

interface Props {
  activePhotoId: string | null;
  activePhotoName: string | null;
  editedPhotoCount: number;
  presetCount: number;
  pluginCount: number;
  analysis: ImageAnalysis | null;
  onRefreshAnalysis: () => void;
  llmCfg: LlmConfig;
  onLlmCfgChange: (cfg: LlmConfig) => void;
  llmDiscovery: LlmDiscoveryResult | null;
  onRefreshModels: () => Promise<void>;
  onRunAiPrompt: (prompt: string, llmCfg: LlmConfig) => Promise<AiEditSuggestion | null>;
  onMatchLookNondestructive: () => Promise<void>;
  onApplyStyleProfile: (profileId: string, profileName: string, strength: number) => Promise<void>;
  onApplyStyleProfileBatch: (profileId: string, profileName: string, strength: number) => Promise<void>;
  mcpInfo: McpHubInfo | null;
  onRefreshMcp: () => void;
  onApplyPresetById: (id: string) => void;
}

const QUICK_PROMPTS = [
  "Làm ảnh nét căng HD, khử mù sương và tăng độ trong",
  "Chỉnh màu phim Đà Lạt sương mờ ấm nhẹ, mịn da tự nhiên",
  "Sài Gòn đêm neon điện ảnh, halation 35mm, tăng chi tiết vùng tối",
  "Phong cách chân dung Hàn Quốc da trắng mịn trong sáng",
  "Màu điện ảnh Hollywood Teal & Orange, tương phản sâu",
  "Đen trắng Leica Monochrom nghệ thuật độ sâu cao",
  "Tối ưu ảnh sản phẩm thương mại nền sạch sắc nét",
];

export const AiMcpHubView: React.FC<Props> = ({
  activePhotoId,
  activePhotoName,
  editedPhotoCount,
  presetCount,
  pluginCount,
  analysis,
  onRefreshAnalysis,
  llmCfg,
  onLlmCfgChange,
  llmDiscovery,
  onRefreshModels,
  onRunAiPrompt,
  onMatchLookNondestructive,
  onApplyStyleProfile,
  onApplyStyleProfileBatch,
  mcpInfo,
  onRefreshMcp,
  onApplyPresetById,
}) => {
  const [prompt, setPrompt] = useState("");
  const [busy, setBusy] = useState(false);
  const [testingLlm, setTestingLlm] = useState(false);
  const [refreshingModels, setRefreshingModels] = useState(false);
  const [testResult, setTestResult] = useState<LlmTestResult | null>(null);
  const [lastResult, setLastResult] = useState<AiEditSuggestion | null>(null);
  const [copied, setCopied] = useState(false);
  const [aiMem, setAiMem] = useState<LocalAiMemoryStatus | null>(null);
  const [aiModelBusy, setAiModelBusy] = useState<string | null>(null);
  const [styleProfiles, setStyleProfiles] = useState<StyleProfileSummary[]>([]);
  const [newStyleName, setNewStyleName] = useState("");
  const [styleStrength, setStyleStrength] = useState(100);
  const [styleBusy, setStyleBusy] = useState(false);
  const [styleMsg, setStyleMsg] = useState<string | null>(null);
  const [midiState, setMidiState] = useState<MidiStateSnapshot>(() => studioMidi.getSnapshot());
  const [museStatus, setMuseStatus] = useState<MuseRemoteMcpStatus | null>(null);
  const [museBusy, setMuseBusy] = useState(false);
  const [museRevealedToken, setMuseRevealedToken] = useState<string | null>(null);
  const [museCopiedKey, setMuseCopiedKey] = useState<string | null>(null);
  const [museErr, setMuseErr] = useState<string | null>(null);

  const refreshMuseStatus = async () => {
    try {
      const st = await api.getMuseRemoteMcpStatus();
      setMuseStatus(st);
      setMuseErr(null);
    } catch (err) {
      setMuseErr(String(err));
    }
  };

  const handleMuseToggle = async (enabled: boolean) => {
    setMuseBusy(true);
    setMuseErr(null);
    try {
      const st = await api.updateMuseRemoteMcpConfig({ enabled });
      setMuseStatus(st);
    } catch (err) {
      setMuseErr(String(err));
    } finally {
      setMuseBusy(false);
    }
  };

  const handleMusePerm = async (permission: MuseRemoteMcpPermission) => {
    setMuseBusy(true);
    setMuseErr(null);
    try {
      const st = await api.updateMuseRemoteMcpConfig({ permission });
      setMuseStatus(st);
    } catch (err) {
      setMuseErr(String(err));
    } finally {
      setMuseBusy(false);
    }
  };

  const handleMuseRevealToken = async () => {
    if (museRevealedToken) {
      setMuseRevealedToken(null);
      return;
    }
    setMuseBusy(true);
    try {
      const res = await api.revealMuseRemoteMcpToken();
      setMuseRevealedToken(res.token);
    } catch (err) {
      setMuseErr(String(err));
    } finally {
      setMuseBusy(false);
    }
  };

  const handleMuseRotateToken = async () => {
    setMuseBusy(true);
    setMuseErr(null);
    try {
      const res = await api.rotateMuseRemoteMcpToken();
      setMuseRevealedToken(res.token);
      await refreshMuseStatus();
    } catch (err) {
      setMuseErr(String(err));
    } finally {
      setMuseBusy(false);
    }
  };

  const handleMuseEnableFullAccess = async () => {
    setMuseBusy(true);
    setMuseErr(null);
    try {
      const st = await api.updateMuseRemoteMcpConfig({ enabled: true, permission: "full" });
      setMuseStatus(st);
      const tokRes = await api.revealMuseRemoteMcpToken();
      setMuseRevealedToken(tokRes.token);
    } catch (err) {
      setMuseErr(String(err));
    } finally {
      setMuseBusy(false);
    }
  };

  const handleCopyMuseFullConfig = async () => {
    if (!museStatus) return;
    try {
      const tok = museRevealedToken ?? (await api.revealMuseRemoteMcpToken()).token;
      setMuseRevealedToken(tok);
      const cfg = JSON.stringify(
        {
          mcpServers: {
            "t-photo-muse": {
              url: museStatus.muse_mcp_url,
              remoteUrl: museStatus.remote_url,
              headers: {
                Authorization: `Bearer ${tok}`,
              },
            },
          },
        },
        null,
        2,
      );
      copyMuseText("muse-json", cfg);
    } catch (err) {
      setMuseErr(String(err));
    }
  };

  const copyMuseText = (key: string, text: string) => {
    navigator.clipboard.writeText(text).catch(() => {});
    setMuseCopiedKey(key);
    window.setTimeout(() => setMuseCopiedKey(null), 1600);
  };

  const refreshAiModels = async () => {
    try {
      const status = await api.getLocalAiModelsStatus();
      setAiMem(status);
    } catch {
      // ignore
    }
  };

  const refreshStyleProfiles = async () => {
    try {
      const list = await api.listStyleProfiles();
      setStyleProfiles(list);
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    refreshAiModels();
    refreshStyleProfiles();
    refreshMuseStatus();
    return studioMidi.subscribeState(setMidiState);
  }, []);

  const handleTrainStyle = async () => {
    const clean = newStyleName.trim() || `T-Style ${new Date().toLocaleDateString("vi-VN")}`;
    setStyleBusy(true);
    setStyleMsg(null);
    try {
      const created = await api.trainStyleProfile(clean, []);
      setNewStyleName("");
      await refreshStyleProfiles();
      setStyleMsg(`Đã học "${created.name}" từ ${created.sample_count} ảnh chỉnh sửa (Ridge Regression <5ms).`);
    } catch (err) {
      setStyleMsg(`Lỗi: ${String(err)}`);
    } finally {
      setStyleBusy(false);
    }
  };

  const handleDeleteStyle = async (id: string) => {
    await api.deleteStyleProfile(id).catch(() => {});
    refreshStyleProfiles();
  };

  const handleAcquireModel = async (modelId: string) => {
    setAiModelBusy(modelId);
    try {
      const status = await api.acquireLocalAiModel(modelId);
      setAiMem(status);
    } finally {
      setAiModelBusy(null);
    }
  };

  const handleUnloadModels = async () => {
    setAiModelBusy("__unload__");
    try {
      const status = await api.unloadLocalAiModels();
      setAiMem(status);
    } finally {
      setAiModelBusy(null);
    }
  };

  const submit = async (text?: string) => {
    const q = (text ?? prompt).trim();
    if (!q || busy) return;
    setBusy(true);
    try {
      const res = await onRunAiPrompt(q, llmCfg);
      if (res) setLastResult(res);
    } finally {
      setBusy(false);
    }
  };

  const handleRefreshModels = async () => {
    setRefreshingModels(true);
    try {
      await onRefreshModels();
    } finally {
      setRefreshingModels(false);
    }
  };

  const handleTestBridge = async () => {
    setTestingLlm(true);
    setTestResult(null);
    try {
      const res = await api.testAiLlmBridge(llmCfg);
      setTestResult(res);
      if (res.ok && !llmCfg.enabled) {
        onLlmCfgChange({ ...llmCfg, enabled: true, model: res.resolved_model });
      }
    } catch (err) {
      setTestResult({
        ok: false,
        resolved_model: llmCfg.model,
        latency_ms: 0,
        explanation: "",
        error: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setTestingLlm(false);
    }
  };

  const copyConfig = () => {
    if (!mcpInfo) return;
    navigator.clipboard.writeText(mcpInfo.mcp_config_json).catch(() => {});
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1800);
  };

  const models = llmDiscovery?.models ?? [];

  return (
    <div className="flex-1 overflow-y-auto p-6">
      <div className="max-w-6xl mx-auto grid grid-cols-1 lg:grid-cols-2 gap-5">
        {/* LEFT COLUMN: AI PHOTO DIRECTOR + LIVE AGY-FORGE LLM BRIDGE + SCENE DIAGNOSIS */}
        <div className="space-y-4">
          <div className="glass-card p-5 space-y-3.5" style={{ border: "1px solid var(--hairline)" }}>
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Bot className="w-4 h-4" style={{ color: "var(--accent-text)" }} />
                <h2 className="text-sm font-semibold">T-Photo AI Director (Tiếng Việt &amp; English)</h2>
              </div>
              <span
                className="flex items-center gap-1.5 text-[10px] font-mono-num px-2.5 py-0.5 rounded-full whitespace-nowrap shrink-0"
                style={{
                  background:
                    llmCfg.enabled && llmDiscovery?.reachable
                      ? "rgba(52, 211, 153, 0.16)"
                      : "var(--control-bg)",
                  color:
                    llmCfg.enabled && llmDiscovery?.reachable ? "var(--ok)" : "var(--ink-2)",
                }}
              >
                <span
                  className="w-1.5 h-1.5 rounded-full"
                  style={{
                    background:
                      llmCfg.enabled && llmDiscovery?.reachable ? "var(--ok)" : "var(--ink-3)",
                  }}
                />
                {llmCfg.enabled && llmDiscovery?.reachable
                  ? `LLM Live · ${llmCfg.model}`
                  : "Rust Local Instant"}
              </span>
            </div>

            <p className="text-xs leading-relaxed" style={{ color: "var(--ink-2)" }}>
              Mô tả phong cách bạn muốn cho <strong>{activePhotoName ?? "ảnh đang mở"}</strong>. T-Photo tự dịch thành công thức Lightroom Develop (Tone Curve, HSL, 3-Way Wheels, Calibration, 3D LUT, Halation, Skin Smooth) và áp ngay lên GPU. Nhấn <kbd className="px-1 py-0.5 rounded font-mono-num text-[10px]" style={{ background: "var(--control-bg)" }}>⌘K</kbd> ngay trong chế độ Chỉnh sửa để gọi nhanh.
            </p>

            <div className="flex gap-2">
              <input
                type="text"
                value={prompt}
                onChange={(e) => setPrompt(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && submit()}
                placeholder="VD: làm ảnh nét căng, màu phim Đà Lạt ấm nhẹ, mịn da..."
                className="flex-1 px-3 py-2 rounded-xl text-xs outline-none"
                style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              />
              <button
                type="button"
                disabled={busy}
                onClick={() => submit()}
                className="px-4 py-2 rounded-xl text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
                style={{ background: "var(--accent)", color: "#FFFFFF" }}
              >
                <Send className="w-3.5 h-3.5" /> {busy ? "Đang chạy..." : "Chỉnh AI"}
              </button>
            </div>

            <div className="flex flex-wrap gap-1.5">
              {QUICK_PROMPTS.map((qp) => (
                <button
                  key={qp}
                  type="button"
                  onClick={() => {
                    setPrompt(qp);
                    submit(qp);
                  }}
                  className="px-2.5 py-1 rounded-lg text-[11px] text-left cursor-pointer transition-opacity hover:opacity-85"
                  style={{ background: "var(--well-bg)", color: "var(--ink-2)" }}
                >
                  {qp}
                </button>
              ))}
            </div>

            {lastResult && (
              <div className="p-3 rounded-xl space-y-2" style={{ background: "var(--accent-soft)" }}>
                <div className="flex items-center justify-between gap-2">
                  <div className="text-xs font-medium" style={{ color: "var(--accent-text)" }}>
                    {lastResult.explanation}
                  </div>
                  <span className="text-[10px] font-mono-num shrink-0 px-1.5 py-0.5 rounded" style={{ background: "var(--panel-bg)", color: "var(--ink-2)" }}>
                    {lastResult.provider}
                  </span>
                </div>
                {lastResult.recommended_preset_ids.length > 0 && (
                  <div className="flex items-center gap-1.5 flex-wrap">
                    <span className="text-[10px]" style={{ color: "var(--ink-2)" }}>Preset gợi ý:</span>
                    {lastResult.recommended_preset_ids.map((pid) => (
                      <button
                        key={pid}
                        type="button"
                        onClick={() => onApplyPresetById(pid)}
                        className="px-2 py-0.5 rounded text-[10px] font-mono-num cursor-pointer"
                        style={{ background: "var(--panel-bg)", color: "var(--ink-1)" }}
                      >
                        {pid}
                      </button>
                    ))}
                  </div>
                )}
              </div>
            )}

            {/* Live LLM Bridge Configuration (agy-forge 127.0.0.1:24180 / Ollama / OpenAI) */}
            <div className="p-3 rounded-xl space-y-2.5" style={{ background: "var(--well-bg)", border: "1px solid var(--hairline)" }}>
              <div className="flex items-center justify-between gap-2">
                <label className="flex items-center gap-2 text-xs font-medium cursor-pointer">
                  <input
                    type="checkbox"
                    checked={llmCfg.enabled}
                    onChange={(e) => onLlmCfgChange({ ...llmCfg, enabled: e.target.checked })}
                  />
                  Live LLM Bridge (agy-forge / Ollama / OpenAI)
                </label>
                <span
                  className="text-[10px] font-mono-num"
                  style={{ color: llmDiscovery?.reachable ? "var(--ok)" : "var(--ink-3)" }}
                >
                  {llmDiscovery?.reachable
                    ? `Online · ${models.length} models`
                    : "Offline (Rust Local fallback)"}
                </span>
              </div>

              <div className="flex gap-1.5">
                <input
                  type="text"
                  value={llmCfg.endpoint_url}
                  onChange={(e) => onLlmCfgChange({ ...llmCfg, endpoint_url: e.target.value })}
                  placeholder="http://127.0.0.1:24180/v1/chat/completions"
                  className="flex-1 px-2.5 py-1.5 rounded-lg text-xs font-mono-num outline-none"
                  style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                />
                <button
                  type="button"
                  disabled={refreshingModels}
                  onClick={handleRefreshModels}
                  className="px-2.5 py-1.5 rounded-lg text-xs flex items-center gap-1 cursor-pointer"
                  style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                  title="Quét /v1/models"
                >
                  <RefreshCw className={`w-3.5 h-3.5 ${refreshingModels ? "animate-spin" : ""}`} />
                </button>
              </div>

              <div className="grid grid-cols-2 gap-2">
                {models.length > 0 ? (
                  <select
                    value={llmCfg.model}
                    onChange={(e) => onLlmCfgChange({ ...llmCfg, model: e.target.value })}
                    className="px-2.5 py-1.5 rounded-lg text-xs font-mono-num outline-none"
                    style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                  >
                    <option value="auto">auto ({llmDiscovery?.selected_model ?? models[0]})</option>
                    {models.map((m) => (
                      <option key={m} value={m}>
                        {m}
                      </option>
                    ))}
                  </select>
                ) : (
                  <input
                    type="text"
                    value={llmCfg.model}
                    onChange={(e) => onLlmCfgChange({ ...llmCfg, model: e.target.value })}
                    placeholder="Model (auto / codex-gpt-6.1-terra)"
                    className="px-2.5 py-1.5 rounded-lg text-xs font-mono-num outline-none"
                    style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                  />
                )}
                <input
                  type="password"
                  value={llmCfg.api_key}
                  onChange={(e) => onLlmCfgChange({ ...llmCfg, api_key: e.target.value })}
                  placeholder="API Key (trống với agy-forge)"
                  className="px-2.5 py-1.5 rounded-lg text-xs font-mono-num outline-none"
                  style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                />
              </div>

              <div className="flex items-center justify-between gap-2 pt-0.5 flex-wrap">
                <div className="flex items-center gap-3 text-[11px]" style={{ color: "var(--ink-2)" }}>
                  <label className="flex items-center gap-1.5 cursor-pointer" title="Đính kèm ảnh preview 768px thực tế vào prompt Vision-LLM">
                    <input
                      type="checkbox"
                      checked={llmCfg.vision_enabled ?? true}
                      onChange={(e) => onLlmCfgChange({ ...llmCfg, vision_enabled: e.target.checked })}
                    />
                    <Eye className="w-3 h-3" /> Vision Preview (768px)
                  </label>
                  <label className="flex items-center gap-1.5 cursor-pointer" title="Render bản Pass-1 rồi gửi lại Vision-LLM tự phản biện (2-Pass Critique)">
                    <input
                      type="checkbox"
                      checked={llmCfg.two_pass_critique ?? false}
                      onChange={(e) => onLlmCfgChange({ ...llmCfg, two_pass_critique: e.target.checked })}
                    />
                    <Wand2 className="w-3 h-3" /> 2-Pass Self-Critique
                  </label>
                </div>
              </div>

              <div className="flex items-center justify-between gap-2 pt-0.5 flex-wrap">
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    disabled={testingLlm}
                    onClick={handleTestBridge}
                    className="px-3 py-1 rounded-lg text-[11px] font-medium flex items-center gap-1.5 cursor-pointer"
                    style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
                  >
                    <PlugZap className="w-3.5 h-3.5" />
                    {testingLlm ? "Đang gọi thử LLM..." : "Test Live LLM Bridge"}
                  </button>
                  <button
                    type="button"
                    disabled={!activePhotoId}
                    onClick={onMatchLookNondestructive}
                    className="px-2.5 py-1 rounded-lg text-[11px] font-medium flex items-center gap-1.5 cursor-pointer disabled:opacity-45"
                    style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                    title="Chọn ảnh mẫu để tự giải thông số Lightroom Develop có thể kéo lại (Non-Destructive)"
                  >
                    <Palette className="w-3.5 h-3.5" /> Khớp Look từ ảnh mẫu
                  </button>
                </div>
                {testResult && (
                  <span
                    className="text-[11px] font-mono-num truncate"
                    style={{ color: testResult.ok ? "var(--ok)" : "var(--err)" }}
                    title={testResult.error ?? testResult.explanation}
                  >
                    {testResult.ok
                      ? `OK · ${testResult.resolved_model} · ${testResult.latency_ms}ms`
                      : `Lỗi: ${testResult.error}`}
                  </span>
                )}
              </div>
            </div>
          </div>

          {/* T-Style Personal Color Learning (100% Local Ridge Regression) */}
          <div className="glass-card p-5 space-y-3" style={{ border: "1px solid var(--hairline)" }}>
            <div className="flex items-center justify-between gap-2">
              <h3 className="text-sm font-semibold flex items-center gap-2">
                <Layers className="w-4 h-4" style={{ color: "var(--accent-text)" }} />
                T-Style Personal Color Learning (100% Local · 0đ)
              </h3>
              <span className="text-[10px] font-mono-num" style={{ color: "var(--ink-3)" }}>
                {editedPhotoCount} ảnh đã chỉnh sẵn sàng
              </span>
            </div>
            <p className="text-xs leading-relaxed" style={{ color: "var(--ink-2)" }}>
              Tự học phong cách kéo màu riêng của bạn từ các ảnh đã chỉnh trong Catalog (Ridge Regression cục bộ trên Apple Silicon, không gửi ảnh lên cloud). Tự thích nghi Exposure &amp; WB theo độ sáng từng ảnh mới.
            </p>
            <div className="flex gap-2">
              <input
                type="text"
                value={newStyleName}
                onChange={(e) => setNewStyleName(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && handleTrainStyle()}
                placeholder="Tên phong cách (VD: Cưới Ngoài Trời 2026)..."
                className="flex-1 px-2.5 py-1.5 rounded-lg text-xs outline-none"
                style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              />
              <button
                type="button"
                disabled={styleBusy || editedPhotoCount === 0}
                onClick={handleTrainStyle}
                className="px-3 py-1.5 rounded-lg text-xs font-semibold cursor-pointer disabled:opacity-45"
                style={{ background: "var(--accent)", color: "#FFFFFF" }}
              >
                {styleBusy ? "Đang học..." : "Học T-Style"}
              </button>
            </div>
            {styleMsg && (
              <div className="text-[11px] font-mono-num" style={{ color: styleMsg.startsWith("Lỗi") ? "var(--err)" : "var(--ok)" }}>
                {styleMsg}
              </div>
            )}
            <div className="flex items-center gap-2 text-[11px]" style={{ color: "var(--ink-2)" }}>
              <span>Cường độ áp T-Style:</span>
              <input
                type="range"
                className="lr-slider flex-1"
                min={20}
                max={150}
                step={5}
                value={styleStrength}
                onChange={(e) => setStyleStrength(Number(e.target.value))}
              />
              <span className="font-mono-num w-9 text-right">{styleStrength}%</span>
            </div>
            {styleProfiles.length > 0 ? (
              <div className="space-y-1.5 max-h-44 overflow-y-auto pr-1">
                {styleProfiles.map((sp) => (
                  <div
                    key={sp.id}
                    className="flex items-center justify-between gap-2 px-2.5 py-2 rounded-xl"
                    style={{ background: "var(--well-bg)" }}
                  >
                    <div className="min-w-0">
                      <div className="text-xs font-semibold truncate">{sp.name}</div>
                      <div className="text-[10px] font-mono-num truncate" style={{ color: "var(--ink-3)" }}>
                        {sp.sample_count} mẫu · B&amp;W {Math.round(sp.bw_ratio * 100)}%
                        {sp.preferred_lut_id ? ` · LUT ${sp.preferred_lut_id}` : ""}
                      </div>
                    </div>
                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        type="button"
                        disabled={!activePhotoId}
                        onClick={() => onApplyStyleProfile(sp.id, sp.name, styleStrength)}
                        className="px-2 py-1 rounded-lg text-[10px] font-medium cursor-pointer disabled:opacity-45"
                        style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
                      >
                        Áp ảnh này
                      </button>
                      <button
                        type="button"
                        onClick={() => onApplyStyleProfileBatch(sp.id, sp.name, styleStrength)}
                        className="px-2 py-1 rounded-lg text-[10px] font-medium cursor-pointer"
                        style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                      >
                        Áp hàng loạt
                      </button>
                      <button
                        type="button"
                        onClick={() => handleDeleteStyle(sp.id)}
                        className="p-1 rounded-lg cursor-pointer opacity-65 hover:opacity-100"
                        style={{ color: "var(--ink-3)" }}
                        title="Xoá T-Style"
                      >
                        <Trash2 className="w-3 h-3" />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            ) : (
              <p className="text-[11px]" style={{ color: "var(--ink-3)" }}>
                Chưa có T-Style Profile. Chỉnh 1–20 ảnh mẫu rồi bấm &quot;Học T-Style&quot; để áp đồng bộ siêu tốc.
              </p>
            )}
          </div>

          {/* Scene Optical & Histogram Diagnosis */}
          <div className="glass-card p-5 space-y-3" style={{ border: "1px solid var(--hairline)" }}>
            <div className="flex items-center justify-between">
              <h3 className="text-sm font-semibold flex items-center gap-2">
                <Sparkles className="w-4 h-4" style={{ color: "var(--accent-text)" }} />
                Chẩn đoán ảnh thông minh (Rust Optical Analyzer)
              </h3>
              <button
                type="button"
                onClick={onRefreshAnalysis}
                className="p-1.5 rounded-lg cursor-pointer"
                style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
                title="Phân tích lại"
              >
                <RefreshCw className="w-3.5 h-3.5" />
              </button>
            </div>

            {analysis ? (
              <div className="space-y-3">
                <div className="grid grid-cols-4 gap-2 text-center">
                  {[
                    ["Độ sáng TB", `${Math.round(analysis.mean_luma * 100)}%`],
                    ["Dải DR", `${Math.round(analysis.dynamic_range * 100)}%`],
                    ["Độ sắc nét", `${Math.round(analysis.sharpness_score)}/100`],
                    ["Cháy sáng", `${analysis.histogram.highlight_clip_pct.toFixed(1)}%`],
                  ].map(([lbl, val]) => (
                    <div key={lbl} className="p-2 rounded-xl" style={{ background: "var(--well-bg)" }}>
                      <div className="text-xs font-semibold font-mono-num">{val}</div>
                      <div className="text-[10px]" style={{ color: "var(--ink-3)" }}>{lbl}</div>
                    </div>
                  ))}
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {analysis.scene_tags.map((tag) => (
                    <span
                      key={tag}
                      className="px-2 py-0.5 rounded-full text-[10px] font-mono-num"
                      style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
                    >
                      #{tag}
                    </span>
                  ))}
                </div>
                <ul className="space-y-1 text-xs" style={{ color: "var(--ink-2)" }}>
                  {analysis.diagnosis.map((line, i) => (
                    <li key={i}>• {line}</li>
                  ))}
                </ul>
              </div>
            ) : (
              <p className="text-xs" style={{ color: "var(--ink-3)" }}>
                Bấm nút làm mới để phân tích chi tiết ảnh đang chọn.
              </p>
            )}
          </div>

          {/* Apple Silicon Local AI Models & < 1.5 GB RAM Budget */}
          <div className="glass-card p-5 space-y-3" style={{ border: "1px solid var(--hairline)" }}>
            <div className="flex items-center justify-between gap-2">
              <h3 className="text-sm font-semibold flex items-center gap-2">
                <HardDrive className="w-4 h-4" style={{ color: "var(--accent-text)" }} />
                Apple Silicon Local AI Studio (&lt; 1.5 GB RAM)
              </h3>
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  disabled={aiModelBusy !== null}
                  onClick={handleUnloadModels}
                  className="px-2 py-1 rounded-lg text-[10px] font-medium flex items-center gap-1 cursor-pointer disabled:opacity-40"
                  style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
                  title="Giải phóng RAM các mô hình AI không dùng (LRU)"
                >
                  <Trash2 className="w-3 h-3" /> Unload RAM
                </button>
                <button
                  type="button"
                  onClick={refreshAiModels}
                  className="p-1 rounded-lg cursor-pointer"
                  style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
                >
                  <RefreshCw className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>

            {aiMem && (
              <>
                <div className="space-y-1">
                  <div className="flex items-center justify-between text-[11px] font-mono-num">
                    <span className="flex items-center gap-1" style={{ color: "var(--ok)" }}>
                      <ShieldCheck className="w-3.5 h-3.5" /> 100% Commercial-Safe (Apache-2.0 / MIT / BSD / ANE)
                    </span>
                    <span style={{ color: "var(--ink-1)" }}>
                      {aiMem.active_ram_mb} / {aiMem.max_ram_budget_mb} MB RAM
                    </span>
                  </div>
                  <div className="w-full h-1.5 rounded-full overflow-hidden" style={{ background: "var(--well-bg)" }}>
                    <div
                      className="h-full rounded-full transition-all"
                      style={{
                        width: `${Math.min(100, Math.round((aiMem.active_ram_mb / Math.max(1, aiMem.max_ram_budget_mb)) * 100))}%`,
                        background: "var(--accent)",
                      }}
                    />
                  </div>
                </div>

                <div className="space-y-1.5 max-h-56 overflow-y-auto pr-1">
                  {aiMem.models.map((m) => (
                    <div
                      key={m.id}
                      className="flex items-center justify-between gap-2 px-2.5 py-2 rounded-xl"
                      style={{ background: "var(--well-bg)" }}
                    >
                      <div className="min-w-0">
                        <div className="flex items-center gap-1.5">
                          <span className="text-xs font-semibold truncate">{m.name}</span>
                          <span
                            className="px-1.5 py-0.5 rounded text-[9px] font-mono-num shrink-0"
                            style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}
                          >
                            {m.license}
                          </span>
                        </div>
                        <div className="text-[10px] truncate" style={{ color: "var(--ink-3)" }}>
                          {m.task} · {m.runtime} · ~{m.ram_mb} MB RAM
                        </div>
                      </div>
                      <button
                        type="button"
                        disabled={m.builtin || aiModelBusy === m.id}
                        onClick={() => handleAcquireModel(m.id)}
                        className="px-2.5 py-1 rounded-lg text-[10px] font-semibold shrink-0 cursor-pointer disabled:opacity-60"
                        style={{
                          background: m.active_in_ram || m.builtin ? "rgba(52,211,153,0.16)" : "var(--accent-soft)",
                          color: m.active_in_ram || m.builtin ? "var(--ok)" : "var(--accent-text)",
                        }}
                      >
                        {m.builtin
                          ? "ANE Built-in"
                          : m.active_in_ram
                            ? "Active RAM"
                            : aiModelBusy === m.id
                              ? "Loading..."
                              : "Warm RAM"}
                      </button>
                    </div>
                  ))}
                </div>
              </>
            )}
          </div>
        </div>

        {/* RIGHT COLUMN: NATIVE RUST MCP 2.0 SERVER HUB (30 TOOLS + LIVE BRIDGE) */}
        <div className="space-y-4">
          {/* MUSE REMOTE MCP CONTROL CARD (Tailscale / Loopback Streamable HTTP) */}
          <div className="glass-card p-5 space-y-3.5" style={{ border: "1px solid var(--hairline)" }}>
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <ShieldCheck className="w-4 h-4" style={{ color: "var(--accent-text)" }} />
                <h2 className="text-sm font-semibold">Muse Remote MCP (Tailscale Streamable HTTP)</h2>
              </div>
              <div className="flex items-center gap-2">
                <span
                  className="flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[10px] font-mono-num whitespace-nowrap shrink-0"
                  style={{
                    background:
                      museStatus?.enabled && museStatus?.running
                        ? "rgba(52, 211, 153, 0.16)"
                        : "var(--control-bg)",
                    color:
                      museStatus?.enabled && museStatus?.running ? "var(--ok)" : "var(--ink-2)",
                  }}
                >
                  <span
                    className="w-1.5 h-1.5 rounded-full"
                    style={{
                      background:
                        museStatus?.enabled && museStatus?.running ? "var(--ok)" : "var(--ink-3)",
                    }}
                  />
                  {museStatus?.enabled ? `Enabled · :${museStatus.port}` : `Off · :${museStatus?.port ?? 54834}`}
                </span>
                <label className="flex items-center gap-1.5 text-xs font-medium cursor-pointer">
                  <input
                    type="checkbox"
                    disabled={museBusy || !museStatus}
                    checked={museStatus?.enabled ?? false}
                    onChange={(e) => handleMuseToggle(e.target.checked)}
                  />
                  Remote
                </label>
              </div>
            </div>

            <p className="text-xs leading-relaxed" style={{ color: "var(--ink-2)" }}>
              Điểm cuối Streamable HTTP riêng trên loopback (<code>127.0.0.1:{museStatus?.port ?? 54834}/muse/mcp</code>) bảo vệ bằng Host/Origin allowlist, Bearer token 256-bit (<code>0600</code>) và phân quyền 3 mức.
            </p>

            {museStatus && (
              <div className="space-y-3">
                {/* 1-Click Enable Full Access + Copy Muse Full Config */}
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    disabled={museBusy || (museStatus.enabled && museStatus.permission === "full")}
                    onClick={handleMuseEnableFullAccess}
                    className="px-3 py-1.5 rounded-lg text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-55"
                    style={{ background: "var(--accent)", color: "#FFFFFF" }}
                  >
                    <Sparkles className="w-3.5 h-3.5" />
                    {museStatus.enabled && museStatus.permission === "full"
                      ? `Muse Full Access Đang Bật (${museStatus.allowed_tool_count}/${museStatus.total_tool_count})`
                      : `1-Click Bật Muse Full Access (${museStatus.total_tool_count}/${museStatus.total_tool_count} tools)`}
                  </button>
                  <button
                    type="button"
                    disabled={museBusy}
                    onClick={handleCopyMuseFullConfig}
                    className="px-2.5 py-1.5 rounded-lg text-[11px] font-medium flex items-center gap-1.5 cursor-pointer"
                    style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
                  >
                    {museCopiedKey === "muse-json" ? <Check className="w-3.5 h-3.5" /> : <Copy className="w-3.5 h-3.5" />}
                    {museCopiedKey === "muse-json" ? "Đã copy Muse Config!" : "Copy Muse JSON Config"}
                  </button>
                </div>

                {/* 3-tier Permission Selector */}
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between text-[11px]">
                    <span style={{ color: "var(--ink-2)" }}>Mức phân quyền Remote</span>
                    <span className="font-mono-num" style={{ color: "var(--ink-3)" }}>
                      {museStatus.allowed_tool_count}/{museStatus.total_tool_count} tools
                    </span>
                  </div>
                  <div className="grid grid-cols-3 gap-1.5">
                    {(
                      [
                        ["read_only", "Read Only"],
                        ["safe_control", "Safe Control"],
                        ["full", "Full Access"],
                      ] as const
                    ).map(([tier, label]) => {
                      const active = museStatus.permission === tier;
                      return (
                        <button
                          key={tier}
                          type="button"
                          disabled={museBusy}
                          onClick={() => handleMusePerm(tier)}
                          className="px-2.5 py-1.5 rounded-lg text-[11px] font-medium cursor-pointer"
                          style={{
                            background: active ? "var(--accent)" : "var(--well-bg)",
                            color: active ? "#FFFFFF" : "var(--ink-2)",
                          }}
                        >
                          {label}
                        </button>
                      );
                    })}
                  </div>
                </div>

                {/* 256-bit Bearer Token Controls */}
                <div className="p-3 rounded-xl space-y-2" style={{ background: "var(--well-bg)" }}>
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[11px] font-medium" style={{ color: "var(--ink-2)" }}>
                      Bearer Token ({museStatus.token_storage})
                    </span>
                    <div className="flex items-center gap-1.5">
                      <button
                        type="button"
                        disabled={museBusy}
                        onClick={handleMuseRevealToken}
                        className="px-2 py-1 rounded-lg text-[10px] font-medium flex items-center gap-1 cursor-pointer"
                        style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                      >
                        <Eye className="w-3 h-3" />
                        {museRevealedToken ? "Ẩn" : "Hiện"}
                      </button>
                      {museRevealedToken && (
                        <button
                          type="button"
                          onClick={() => copyMuseText("token", museRevealedToken)}
                          className="px-2 py-1 rounded-lg text-[10px] font-medium flex items-center gap-1 cursor-pointer"
                          style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
                        >
                          {museCopiedKey === "token" ? <Check className="w-3 h-3" /> : <Copy className="w-3 h-3" />}
                          {museCopiedKey === "token" ? "Đã copy" : "Copy"}
                        </button>
                      )}
                      <button
                        type="button"
                        disabled={museBusy}
                        onClick={handleMuseRotateToken}
                        className="px-2 py-1 rounded-lg text-[10px] font-medium flex items-center gap-1 cursor-pointer"
                        style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                      >
                        <RefreshCw className="w-3 h-3" /> Rotate
                      </button>
                    </div>
                  </div>
                  <div className="text-[11px] font-mono-num break-all select-text" style={{ color: "var(--ink-1)" }}>
                    {museRevealedToken ?? museStatus.token_hint}
                  </div>
                </div>

                {/* Endpoint & Tailscale Serve Command */}
                <div className="p-3 rounded-xl space-y-1.5" style={{ background: "var(--well-bg)" }}>
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[11px] font-medium" style={{ color: "var(--ink-2)" }}>
                      Tailscale Serve Command
                    </span>
                    <button
                      type="button"
                      onClick={() => copyMuseText("serve", museStatus.serve_command)}
                      className="px-2 py-0.5 rounded-lg text-[10px] font-medium flex items-center gap-1 cursor-pointer"
                      style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
                    >
                      {museCopiedKey === "serve" ? <Check className="w-3 h-3" /> : <Copy className="w-3 h-3" />}
                      {museCopiedKey === "serve" ? "Đã copy" : "Copy"}
                    </button>
                  </div>
                  <div className="text-[10px] font-mono-num break-all select-text" style={{ color: "var(--ink-1)" }}>
                    {museStatus.serve_command}
                  </div>
                  <div className="text-[10px] font-mono-num" style={{ color: "var(--ink-3)" }}>
                    Remote URL: {museStatus.remote_url}
                  </div>
                  <div className="text-[10px] font-mono-num pt-1" style={{ color: "var(--ink-3)" }}>
                    Headless (khi đóng app): <code>t-photo-mcp --serve-muse --enable-full</code>
                  </div>
                </div>
              </div>
            )}

            {(museErr || museStatus?.error) && (
              <div className="text-[11px] font-mono-num" style={{ color: "var(--err)" }}>
                {museErr ?? museStatus?.error}
              </div>
            )}
          </div>

          <div className="glass-card p-5 space-y-3.5" style={{ border: "1px solid var(--hairline)" }}>
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Terminal className="w-4 h-4" style={{ color: "var(--accent-text)" }} />
                <h2 className="text-sm font-semibold">Native Rust MCP Server (`t-photo-mcp`)</h2>
              </div>
              <span
                className="flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[10px] font-mono-num whitespace-nowrap shrink-0"
                style={{ background: "rgba(52, 211, 153, 0.16)", color: "var(--ok)" }}
              >
                <span className="w-1.5 h-1.5 rounded-full bg-emerald-400" />
                Bridge Online · 37421
              </span>
            </div>

            <p className="text-xs leading-relaxed" style={{ color: "var(--ink-2)" }}>
              Kết nối trực tiếp <strong>Antigravity, Claude Desktop, Cursor hoặc Codex</strong> với T-Photo qua giao thức chuẩn MCP JSON-RPC 2.0 để phân tích ảnh, áp {presetCount} preset, chạy {pluginCount} plugin, xử lý hàng loạt bằng Rust Rayon hoặc điều khiển trực tiếp cửa sổ Studio.
            </p>

            {mcpInfo && (
              <>
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between">
                    <span className="text-[11px] font-medium" style={{ color: "var(--ink-2)" }}>
                      Cấu hình MCP sẵn sàng dán (Claude / Cursor / Antigravity)
                    </span>
                    <button
                      type="button"
                      onClick={copyConfig}
                      className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-medium cursor-pointer"
                      style={{ background: "var(--accent-soft)", color: "var(--accent-text)" }}
                    >
                      {copied ? <Check className="w-3 h-3" /> : <Copy className="w-3 h-3" />}
                      {copied ? "Đã copy!" : "Copy Config"}
                    </button>
                  </div>
                  <pre
                    className="p-3 rounded-xl text-[11px] font-mono-num overflow-x-auto select-text"
                    style={{ background: "var(--well-bg)", color: "var(--ink-1)" }}
                  >
                    {mcpInfo.mcp_config_json}
                  </pre>
                </div>

                {/* 14 MCP Tools Explorer */}
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between">
                    <span className="text-xs font-semibold flex items-center gap-1.5">
                      <Cpu className="w-3.5 h-3.5" style={{ color: "var(--accent-text)" }} />
                      {mcpInfo.tools.length} MCP Tools sẵn sàng
                    </span>
                    <button
                      type="button"
                      onClick={onRefreshMcp}
                      className="p-1 rounded cursor-pointer"
                      style={{ color: "var(--ink-3)" }}
                    >
                      <RefreshCw className="w-3.5 h-3.5" />
                    </button>
                  </div>
                  <div className="max-h-60 overflow-y-auto space-y-1.5 pr-1">
                    {mcpInfo.tools.map((tool) => (
                      <div key={tool.name} className="p-2.5 rounded-xl" style={{ background: "var(--well-bg)" }}>
                        <div className="text-xs font-semibold font-mono-num" style={{ color: "var(--accent-text)" }}>
                          {tool.name}
                        </div>
                        <div className="text-[11px] mt-0.5 leading-snug" style={{ color: "var(--ink-2)" }}>
                          {tool.description}
                        </div>
                      </div>
                    ))}
                  </div>
                </div>

                {/* Live MCP Bridge Activity Log */}
                <div className="space-y-1.5">
                  <span className="text-xs font-semibold flex items-center gap-1.5">
                    <Activity className="w-3.5 h-3.5" style={{ color: "var(--ok)" }} />
                    Nhật ký Live MCP Bridge ({mcpInfo.logs.length})
                  </span>
                  <div className="max-h-32 overflow-y-auto space-y-1">
                    {mcpInfo.logs.length === 0 ? (
                      <p className="text-[11px] py-2" style={{ color: "var(--ink-3)" }}>
                        Chưa có lệnh MCP nào gửi tới Studio. Gọi tool <code>studio_live_command</code> từ AI Agent để điều khiển trực tiếp!
                      </p>
                    ) : (
                      mcpInfo.logs.map((log) => (
                        <div
                          key={log.id}
                          className="flex items-center justify-between px-2.5 py-1 rounded-lg text-[11px] font-mono-num"
                          style={{ background: "var(--well-bg)" }}
                        >
                          <span className="truncate">{log.summary}</span>
                          <span style={{ color: "var(--ink-3)" }}>
                            {new Date(log.timestamp).toLocaleTimeString("vi-VN")}
                          </span>
                        </div>
                      ))
                    )}
                  </div>
                </div>
              </>
            )}

            {/* Hardware MIDI Controller (WebMIDI · Loupedeck / MIDI2LR / TourBox) */}
            <div className="pt-3 border-t space-y-2.5" style={{ borderColor: "var(--hairline)" }}>
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs font-semibold flex items-center gap-1.5">
                  <Sliders className="w-3.5 h-3.5" style={{ color: "var(--accent-text)" }} />
                  Bàn điều khiển phần cứng (WebMIDI · Loupedeck / MIDI2LR)
                </span>
                <button
                  type="button"
                  onClick={() => studioMidi.connect()}
                  className="px-2.5 py-1 rounded-lg text-[10px] font-semibold cursor-pointer"
                  style={{
                    background: midiState.connected ? "rgba(34,197,94,0.18)" : "var(--accent-soft)",
                    color: midiState.connected ? "#4ADE80" : "var(--accent-text)",
                  }}
                >
                  {midiState.connected
                    ? `Đã kết nối (${midiState.devices.length} thiết bị)`
                    : "Kết nối MIDI"}
                </button>
              </div>
              {midiState.error && (
                <div className="text-[10px]" style={{ color: "var(--warn)" }}>
                  {midiState.error}
                </div>
              )}
              {midiState.lastEventText && (
                <div className="text-[10px] font-mono-num" style={{ color: "var(--ok)" }}>
                  Tín hiệu mới nhất: {midiState.lastEventText}
                </div>
              )}
              <div className="grid grid-cols-3 gap-1.5">
                {MIDI_PARAM_SPECS.map((spec) => {
                  const isLearning = midiState.learningTarget === spec.key;
                  return (
                    <button
                      key={spec.key}
                      type="button"
                      onClick={() => studioMidi.startLearn(isLearning ? null : spec.key)}
                      className="flex items-center justify-between px-2 py-1 rounded-lg text-[10px] cursor-pointer"
                      style={{
                        background: isLearning ? "var(--accent-soft)" : "var(--well-bg)",
                        color: isLearning ? "var(--accent-text)" : "var(--ink-2)",
                      }}
                      title="Bấm để bật MIDI Learn rồi vặn núm trên bàn điều khiển"
                    >
                      <span className="truncate">{spec.label}</span>
                      <span className="font-mono-num ml-1">
                        {isLearning ? "Learn…" : `CC${midiState.mappings[spec.key]}`}
                      </span>
                    </button>
                  );
                })}
              </div>
              <p className="text-[10px]" style={{ color: "var(--ink-3)" }}>
                Gán núm xoay trực tiếp bằng MIDI Learn (CC 1–9 mặc định; Note C3/D3/E3/F3 = Undo / Redo / Pick / Reject).
              </p>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
