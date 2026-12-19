// language: TypeScript, file: src/components/ShortcutModal.tsx, target: React 19
import React from "react";
import { X } from "lucide-react";

interface Props {
  open: boolean;
  onClose: () => void;
}

const SHORTCUTS: Array<[string, string]> = [
  ["\\", "Chuyển nhanh Ảnh gốc / Sau khi chỉnh (Before / After)"],
  ["Y", "Bật / tắt So sánh chia đôi Before | After"],
  ["J", "Cảnh báo vùng cháy sáng (Đỏ) & bệt tối (Xanh)"],
  ["R", "Bật / tắt chế độ Crop & Lưới bố cục"],
  ["H", "Smart Heal / Clone Stamp (kéo nét liên tục, Option+Click chọn mẫu)"],
  ["A", "Chú thích ảnh: Mũi tên, Số 1-2-3, Che mờ Blur, Mosaic, Khung, Chữ"],
  ["L", "Gắn Logo Thương hiệu PNG / Đóng dấu Tile"],
  ["[ / ]", "Thu nhỏ / phóng to cỡ cọ Heal, AI Xoá vật thể & Mask Brush"],
  ["W", "Bật ống hút chấm Cân bằng trắng (WB Eyedropper)"],
  ["⌘ ⇧ B", "Mở Lightroom Batch Folder Studio (Auto Crop + Preset + Logo + Đổi tên)"],
  ["⌘ ⇧ P", "Mở Command Palette tìm nhanh mọi lệnh & Preset"],
  ["⌘ K", "Mở thanh lệnh AI Director ngay trong Chỉnh sửa"],
  ["⌘ Z / ⌘ ⇧ Z", "Hoàn tác / Làm lại không giới hạn"],
  ["⌘ ⇧ C / ⌘ ⇧ V", "Copy / Paste toàn bộ thông số Develop"],
  ["⌘ ⇧ A", "Chạy AI Auto Enhance 1 chạm"],
  ["⌘ O / ⌘ E", "Nhập ảnh mới / Xuất ảnh chất lượng cao"],
  ["← / →", "Chuyển ảnh trước / sau trong Filmstrip"],
  ["0 – 5", "Đánh sao nhanh (0 để xoá sao)"],
  ["P / X / U", "Đánh dấu Pick / Reject / Gỡ cờ (Lightroom)"],
  ["⌘ 1 – ⌘ 4", "Chuyển nhanh Thư viện · Chỉnh sửa · Plugins · AI & MCP"],
  ["F6 / F7 / F8", "Ẩn / hiện Filmstrip · Bảng Preset · Bảng Thông số"],
  ["Double-Click", "Nháy đúp vào bất kỳ thanh trượt nào để Reset về 0"],
];

export const ShortcutModal: React.FC<Props> = ({ open, onClose }) => {
  if (!open) return null;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4" style={{ background: "rgba(0,0,0,0.58)" }}>
      <div
        className="w-full max-w-lg rounded-2xl p-5 space-y-3 glass-panel"
        style={{ border: "1px solid var(--hairline-strong)" }}
      >
        <div className="flex items-center justify-between">
          <h3 className="text-sm font-semibold">Phím tắt chuẩn Lightroom · T-Photo</h3>
          <button type="button" onClick={onClose} className="p-1 rounded-lg cursor-pointer" style={{ color: "var(--ink-3)" }}>
            <X className="w-4 h-4" />
          </button>
        </div>
        <div className="divide-y" style={{ borderColor: "var(--hairline)" }}>
          {SHORTCUTS.map(([keys, desc]) => (
            <div key={keys} className="py-1.5 flex items-center justify-between gap-4 text-xs">
              <span style={{ color: "var(--ink-2)" }}>{desc}</span>
              <kbd
                className="px-2 py-0.5 rounded font-mono-num text-[11px] shrink-0"
                style={{ background: "var(--control-bg)", color: "var(--ink-1)" }}
              >
                {keys}
              </kbd>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
};
