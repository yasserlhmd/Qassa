import { useEffect, useState } from "react";
import { stockApi, type StockItem } from "../api";
import { useT } from "../i18n";
import type { Credit } from "../types";
import type { AiMark } from "../sceneMath";

/** A picture or clip found online, downloaded, with its credit (or one
 * made with AI on this computer, with its AI mark). */
export interface StockPick { path: string; credit: Credit; seconds: number; id: string; made?: AiMark | null }

function Thumb(p: { item: StockItem }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    let made: string | null = null;
    stockApi.preview(p.item.id).then(
      (u) => {
        made = u;
        if (live) setSrc(u);
        else URL.revokeObjectURL(u);
      },
      () => {},
    );
    return () => {
      live = false;
      if (made) URL.revokeObjectURL(made);
    };
  }, [p.item.id]);
  return src ? <img src={src} alt="" /> : <span className="nf-stock-blank" />;
}

/**
 * "Find pictures for my words": free pictures (and, with the person's own
 * Pexels or Pixabay key, clips) found online for the words typed. Only
 * licences that allow use in a video are shown; each keeps its credit.
 */
export function StockPicker(p: { words: string; clips: boolean; picked: StockPick[]; onPicked: (picks: StockPick[]) => void; onError: (e: unknown) => void }) {
  const t = useT();
  const [query, setQuery] = useState(p.words);
  const [kind, setKind] = useState<"photo" | "video">("photo");
  const [items, setItems] = useState<StockItem[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  useEffect(() => setQuery(p.words), [p.words]);

  async function search() {
    if (!query.trim()) return;
    setBusy("search");
    try {
      setItems(await stockApi.search(query, kind));
    } catch (e) {
      p.onError(e);
    } finally {
      setBusy(null);
    }
  }

  async function toggle(item: StockItem) {
    if (p.picked.some((x) => x.id === item.id)) {
      p.onPicked(p.picked.filter((x) => x.id !== item.id));
      return;
    }
    setBusy(item.id);
    try {
      // The credit comes back as kept when it was found, not from this window.
      const got = await stockApi.fetch(item.id);
      p.onPicked([...p.picked, { path: got.path, credit: got.credit, seconds: item.kind === "video" ? got.seconds : 0, id: item.id }]);
    } catch (e) {
      p.onError(e);
    } finally {
      setBusy(null);
    }
  }

  return (
    <div className="ad-q nf-stock" data-testid="nf-stock">
      <div className="field-label strong">{t("nfStockTitle")}</div>
      <div className="ad-row">
        <input className="text-input grow" dir="auto" value={query} onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === "Enter" && search()} aria-label={t("nfStockTitle")} data-testid="nf-stock-query" />
        <button className="soft" onClick={search} disabled={!query.trim() || busy === "search"} data-testid="nf-stock-search">
          {busy === "search" ? t("nfStockSearching") : t("nfStockSearch")}
        </button>
      </div>
      {p.clips && (
        <div className="chips" role="radiogroup" aria-label={t("nfStockTitle")}>
          {(["photo", "video"] as const).map((k) => (
            <button key={k} role="radio" aria-checked={kind === k} className={`chip${kind === k ? " on" : ""}`} onClick={() => { setKind(k); setItems(null); }} data-testid={`nf-stock-${k}`}>
              {t(k === "photo" ? "nfStockPictures" : "nfStockClips")}
            </button>
          ))}
        </div>
      )}
      {items?.length === 0 && <p className="panel-note">{t("nfStockNone")}</p>}
      {items && items.length > 0 && (
        <div className="nf-stock-grid">
          {items.map((it) => {
            const on = p.picked.some((x) => x.id === it.id);
            return (
              <button key={it.id} className={`nf-stock-item${on ? " on" : ""}`} aria-pressed={on} onClick={() => toggle(it)} disabled={busy === it.id} data-testid="nf-stock-item" title={it.credit.title || it.credit.author || it.credit.site}>
                <Thumb item={it} />
                <span className="nf-stock-credit">
                  <bdi>{it.credit.author || it.credit.site}</bdi>
                  <bdi dir="ltr">{it.credit.licence}</bdi>
                </span>
              </button>
            );
          })}
        </div>
      )}
      <p className="panel-note">{t("nfStockNote")}</p>
    </div>
  );
}
