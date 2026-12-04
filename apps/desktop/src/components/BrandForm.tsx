import { open } from "@tauri-apps/plugin-dialog";
import { useT, type Key } from "../i18n";
import { SWATCHES, cleanHandle, isHex } from "../titlesMath";
import type { Brand, Corner } from "../types";
import { fileName } from "../types";

const CORNERS: { corner: Corner; label: Key }[] = [
  { corner: "topLeft", label: "cornerTopLeft" },
  { corner: "topRight", label: "cornerTopRight" },
  { corner: "bottomLeft", label: "cornerBottomLeft" },
  { corner: "bottomRight", label: "cornerBottomRight" },
];

interface Props {
  brand: Brand;
  onChange: (b: Brand) => void;
  /** Offer "show on this video" (only inside a video). */
  showToggle: boolean;
}

/** Logo, handle, corner and colour. Every change is saved at once. */
export function BrandForm({ brand, onChange, showToggle }: Props) {
  const t = useT();
  const set = (change: Partial<Brand>) => onChange({ ...brand, ...change });

  async function chooseLogo() {
    // End-to-end tests answer the system file picker through this hook.
    const hook = (window as { __qassaPickFile?: () => string }).__qassaPickFile;
    const picked = hook ? hook() : await open({ multiple: false, filters: [{ name: "Pictures", extensions: ["png", "jpg", "jpeg", "webp"] }] });
    if (typeof picked === "string") set({ logo: picked });
  }

  return (
    <div className="brand-form" data-testid="brand-form">
      {showToggle && (
        <label className="switch">
          <input type="checkbox" checked={brand.show} onChange={(e) => set({ show: e.target.checked })} data-testid="brand-show" />
          <span>{t("brandShow")}</span>
        </label>
      )}
      <label className="field-label" htmlFor="brand-handle">
        {t("brandHandle")}
      </label>
      <input
        id="brand-handle"
        className="text-input"
        dir="ltr"
        placeholder="@yourname"
        defaultValue={brand.handle}
        key={brand.handle}
        maxLength={40}
        data-testid="brand-handle"
        onBlur={(e) => {
          const h = cleanHandle(e.target.value);
          if (h !== brand.handle) set({ handle: h });
        }}
        onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
      />
      <div className="field-label">{t("brandLogo")}</div>
      <div className="brand-logo-row">
        <button className="soft" onClick={chooseLogo} data-testid="brand-logo">
          {t("brandChooseLogo")}
        </button>
        {brand.logo ? (
          <>
            <bdi className="brand-logo-name" title={brand.logo}>
              {fileName(brand.logo)}
            </bdi>
            <button className="ghost icon-only" onClick={() => set({ logo: null })} title={t("brandNoLogo")} aria-label={t("brandNoLogo")}>
              ✕
            </button>
          </>
        ) : (
          <span className="panel-note">{t("brandNoLogo")}</span>
        )}
      </div>
      <div className="field-label">{t("brandCorner")}</div>
      {/* A small picture of the frame: the corner is picked where it will be. */}
      <div className="corner-pick" dir="ltr" role="radiogroup" aria-label={t("brandCorner")}>
        {CORNERS.map((c) => (
          <button
            key={c.corner}
            role="radio"
            aria-checked={brand.corner === c.corner}
            className={`corner-dot corner-${c.corner}${brand.corner === c.corner ? " on" : ""}`}
            onClick={() => set({ corner: c.corner })}
            title={t(c.label)}
            aria-label={t(c.label)}
            data-corner={c.corner}
          />
        ))}
      </div>
      <div className="field-label">{t("brandColour")}</div>
      <div className="swatches" dir="ltr">
        {SWATCHES.map((c) => (
          <button
            key={c}
            className={brand.accent.toLowerCase() === c ? "swatch on" : "swatch"}
            style={{ background: c }}
            onClick={() => set({ accent: c })}
            aria-label={c}
            aria-pressed={brand.accent.toLowerCase() === c}
            data-swatch={c}
          />
        ))}
        <input
          type="color"
          className="swatch swatch-custom"
          defaultValue={isHex(brand.accent) ? brand.accent : "#ff7a45"}
          key={brand.accent}
          onBlur={(e) => e.target.value !== brand.accent && set({ accent: e.target.value })}
          aria-label={t("brandColour")}
        />
      </div>
    </div>
  );
}
