// language: TypeScript, file: src/components/Filmstrip.tsx, target: React 19
import React from "react";
import { Star } from "lucide-react";
import type { CatalogPhoto } from "../types/photo";

interface Props {
  photos: CatalogPhoto[];
  thumbnails: Record<string, string>;
  activePhotoId: string | null;
  onSelectPhoto: (id: string) => void;
}

export const Filmstrip: React.FC<Props> = ({ photos, thumbnails, activePhotoId, onSelectPhoto }) => {
  return (
    <div
      className="h-[88px] shrink-0 border-t glass-panel px-3 py-2 flex items-center gap-2 overflow-x-auto"
      style={{ borderColor: "var(--hairline)" }}
    >
      {photos.map((photo) => {
        const active = photo.id === activePhotoId;
        const thumb = thumbnails[photo.id];
        return (
          <button
            key={photo.id}
            type="button"
            onClick={() => onSelectPhoto(photo.id)}
            className="relative shrink-0 h-[68px] w-[102px] rounded-lg overflow-hidden cursor-pointer transition-transform"
            style={{
              background: "#0B0D12",
              outline: active ? "2px solid var(--accent)" : "1px solid var(--hairline)",
              transform: active ? "scale(1.03)" : "scale(1)",
            }}
          >
            {thumb ? (
              <img src={thumb} alt={photo.filename} className="w-full h-full object-cover" />
            ) : (
              <div className="w-full h-full flex items-center justify-center text-[9px]" style={{ color: "var(--ink-3)" }}>
                ...
              </div>
            )}
            {photo.edited && (
              <span
                className="absolute top-1 right-1 w-2 h-2 rounded-full"
                style={{ background: "var(--accent)" }}
                title="Đã chỉnh sửa"
              />
            )}
            {photo.rating > 0 && (
              <span
                className="absolute bottom-1 left-1 flex items-center gap-0.5 px-1 rounded text-[8px] font-mono-num"
                style={{ background: "rgba(0,0,0,0.68)", color: "#FBBF24" }}
              >
                <Star className="w-2 h-2" fill="currentColor" />
                {photo.rating}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
};
