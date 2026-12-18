// language: TypeScript, file: src/components/AiMcpHubView.tsx, target: React 19
import React, { useState } from "react";
import {
  Activity,
  Bot,
  Check,
  Copy,
  Cpu,
  RefreshCw,
  Send,
  Sparkles,
  Terminal,
} from "lucide-react";
import type { AiEditSuggestion, ImageAnalysis, LlmConfig, McpHubInfo } from "../types/photo";

interface Props {
  activePhotoName: string | null;
  analysis: ImageAnalysis | null;
  onRefreshAnalysis: () => void;
  onRunAiPrompt: (prompt: string, llmCfg: LlmConfig) => Promise<AiEditSuggestion | null>;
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
  activePhotoName,
  analysis,
  onRefreshAnalysis,
  onRunAiPrompt,
  mcpInfo,
  onRefreshMcp,
  onApplyPresetById,
}) => {
  const [prompt, setPrompt] = useState("");
  const [busy, setBusy] = useState(false);
  const [lastResult, setLastResult] = useState<AiEditSuggestion | null>(null);
  const [copied, setCopied] = useState(false);
  const [llmCfg, setLlmCfg] = useState<LlmConfig>({
    endpoint_url: "http://127.0.0.1:24180/v1/chat/completions",
    api_key: "",
    model: "auto",
    enabled: false,
  });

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

  const copyConfig = () => {
    if (!mcpInfo) return;
    navigator.clipboard.writeText(mcpInfo.mcp_config_json).catch(() => {});
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1800);
  };

  return (
    <div className="flex-1 overflow-y-auto p-6">
      <div className="max-w-6xl mx-auto grid grid-cols-1 lg:grid-cols-2 gap-5">
        {/* LEFT COLUMN: AI PHOTO DIRECTOR + SCENE DIAGNOSIS */}
        <div className="space-y-4">
          <div className="glass-card p-5 space-y-3.5" style={{ border: "1px solid var(--hairline)" }}>
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Bot className="w-4 h-4" style={{ color: "var(--accent-text)" }} />
                <h2 className="text-sm font-semibold">T-Photo AI Director (Tiếng Việt &amp; English)</h2>
              </div>
              <span className="text-[10px] font-mono-num px-2 py-0.5 rounded-full" style={{ background: "var(--control-bg)", color: "var(--ink-2)" }}>
                {llmCfg.enabled ? "LLM Bridge Active" : "Rust Local Instant"}
              </span>
            </div>

            <p className="text-xs leading-relaxed" style={{ color: "var(--ink-2)" }}>
              Mô tả phong cách bạn muốn cho <strong>{activePhotoName ?? "ảnh đang mở"}</strong>. T-Photo tự dịch thành công thức Lightroom Develop (Tone Curve, HSL, 3-Way Wheels, Calibration, Halation, Skin Smooth) và áp ngay lên GPU.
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
                <div className="text-xs font-medium" style={{ color: "var(--accent-text)" }}>
                  {lastResult.explanation}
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

            {/* Optional Live LLM / agy-forge Bridge Configuration */}
            <details className="pt-1">
              <summary className="text-[11px] cursor-pointer font-medium" style={{ color: "var(--ink-3)" }}>
                Cấu hình kết nối LLM Bridge tuỳ chọn (agy-forge / Ollama / OpenAI)
              </summary>
              <div className="mt-2.5 p-3 rounded-xl space-y-2" style={{ background: "var(--well-bg)" }}>
                <label className="flex items-center gap-2 text-xs cursor-pointer">
                  <input
                    type="checkbox"
                    checked={llmCfg.enabled}
                    onChange={(e) => setLlmCfg({ ...llmCfg, enabled: e.target.checked })}
                  />
                  Bật gọi LLM Bridge (tự fallback về Rust Local nếu offline)
                </label>
                <input
                  type="text"
                  value={llmCfg.endpoint_url}
                  onChange={(e) => setLlmCfg({ ...llmCfg, endpoint_url: e.target.value })}
                  placeholder="Endpoint URL (vd: http://127.0.0.1:24180/v1/chat/completions)"
                  className="w-full px-2.5 py-1.5 rounded-lg text-xs font-mono-num outline-none"
                  style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                />
                <div className="grid grid-cols-2 gap-2">
                  <input
                    type="text"
                    value={llmCfg.model}
                    onChange={(e) => setLlmCfg({ ...llmCfg, model: e.target.value })}
                    placeholder="Model (vd: auto, gpt-4o)"
                    className="px-2.5 py-1.5 rounded-lg text-xs font-mono-num outline-none"
                    style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                  />
                  <input
                    type="password"
                    value={llmCfg.api_key}
                    onChange={(e) => setLlmCfg({ ...llmCfg, api_key: e.target.value })}
                    placeholder="API Key (nếu cần)"
                    className="px-2.5 py-1.5 rounded-lg text-xs font-mono-num outline-none"
                    style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
                  />
                </div>
              </div>
            </details>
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
        </div>

        {/* RIGHT COLUMN: NATIVE RUST MCP SERVER HUB (14 TOOLS + LIVE BRIDGE) */}
        <div className="space-y-4">
          <div className="glass-card p-5 space-y-3.5" style={{ border: "1px solid var(--hairline)" }}>
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Terminal className="w-4 h-4" style={{ color: "var(--accent-text)" }} />
                <h2 className="text-sm font-semibold">Native Rust MCP Server (`t-photo-mcp`)</h2>
              </div>
              <span
                className="flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[10px] font-mono-num"
                style={{ background: "rgba(52, 211, 153, 0.14)", color: "var(--ok)" }}
              >
                <span className="w-1.5 h-1.5 rounded-full bg-emerald-400" />
                Bridge Online · 37421
              </span>
            </div>

            <p className="text-xs leading-relaxed" style={{ color: "var(--ink-2)" }}>
              Kết nối trực tiếp <strong>Antigravity, Claude Desktop, Cursor hoặc Codex</strong> với T-Photo qua giao thức chuẩn MCP JSON-RPC 2.0 để phân tích ảnh, áp 96 preset, chạy 18 plugin, xử lý hàng loạt bằng Rust Rayon hoặc điều khiển trực tiếp cửa sổ Studio.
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
          </div>
        </div>
      </div>
    </div>
  );
};
