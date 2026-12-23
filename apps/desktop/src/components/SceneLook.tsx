import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { stockApi, type StockItem } from "../api";
import { num, type AdScript } from "../adsMath";
import { CARD_LOOKS, cardCss, lookFor, photoWords, sceneCards, withPictures, type CardPicture } from "../cardMath";
import { useLang, useT } from "../i18n";
import type { IdeaCard } from "../ideaMath";
import { useThumbs } from "../mediaCache";
import { pickFiles } from "../pick";
import { offered } from "../platform";
import { stockQuery } from "../sceneMath";
import { IconArt } from "./IconArt";

const PHOTO_EXTENSIONS = ["jpg", "jpeg", "png", "webp"];
/** What is behind the words. */
type Behind = "painted" | "own" | "online";
/** The free photos found for one part, and which of them is used. */
interface Found { items: StockItem[]; at: number }

export interface SceneLookState {
  cards: IdeaCard[];
  look: number;
  setLook: (look: number) => void;
  behind: Behind;
  own: string[];
  found: Record<number, Found>;
  searching: boolean;
  /** Free photos are chosen, but searching online is still off. */
  asking: boolean;
  choose: (behind: Behind) => void;
  allow: () => void;
  another: (card: number) => void;
  /** The cards as they are made, their photos downloaded. */
  finished: () => Promise<IdeaCard[]>;
}

/** How a made video looks: its colours, and what is behind the words. */
export function useSceneLook(script: AdScript | null, topic: string, onError: (e: unknown) => void): SceneLookState {
  const cards = useMemo(() => (script ? sceneCards(script, topic) : []), [script, topic]);
  const [look, setLook] = useState(() => lookFor(topic));
  const [behind, setBehind] = useState<Behind>("painted");
  const [own, setOwn] = useState<string[]>([]);
  const [found, setFound] = useState<Record<number, Found>>({});
  const [searching, setSearching] = useState(false);
  const [asking, setAsking] = useState(false);
  const cache = useRef(new Map<string, StockItem[]>());

  // What to look for, part by part. Typing in a line changes it only when its subject changes.
  const wanted = cards.map((c) => {
    const words = photoWords(c, topic);
    return (words.length ? words : [stockQuery(topic, 2)].filter(Boolean)).join("|");
  });
  const wantedKey = wanted.join("\n");
  useEffect(() => {
    if (behind !== "online") return;
    let live = true;
    (async () => {
      setSearching(true);
      const next: Record<number, Found> = {};
      const used = new Set<string>();
      for (const [i, words] of wantedKey.split("\n").entries()) {
        for (const query of words.split("|").filter(Boolean)) {
          const items = cache.current.get(query) ?? (await stockApi.search(query, "photo")).filter((x) => x.width === 0 || x.width >= 600);
          cache.current.set(query, items);
          if (!live) return;
          if (items.length === 0) continue;
          // Each part gets a photo of its own while there are enough.
          const at = Math.max(0, items.findIndex((x) => !used.has(x.id)));
          used.add(items[at].id);
          next[i] = { items, at };
          setFound({ ...next });
          break;
        }
      }
    })()
      .catch((e) => {
        if (!live) return;
        setBehind("painted");
        onError(e);
      })
      .finally(() => live && setSearching(false));
    return () => {
      live = false;
    };
  }, [behind, wantedKey, onError]);

  const choose = useCallback(
    async (next: Behind) => {
      setAsking(false);
      try {
        if (next === "own") {
          const paths = await pickFiles({ filters: [{ name: "Photos", extensions: PHOTO_EXTENSIONS }] });
          if (paths.length === 0) return;
          setOwn(paths);
        }
        if (next === "online" && !(await stockApi.state()).on) return setAsking(true);
        setBehind(next);
      } catch (e) {
        onError(e);
      }
    },
    [onError],
  );
  const allow = useCallback(() => {
    stockApi.set(true).then(() => {
      setAsking(false);
      setBehind("online");
    }, onError);
  }, [onError]);
  const another = useCallback((card: number) => setFound((f) => (f[card] ? { ...f, [card]: { ...f[card], at: (f[card].at + 1) % f[card].items.length } } : f)), []);

  const finished = useCallback(async () => {
    if (behind === "painted") return cards;
    if (behind === "own") return withPictures(cards, own, {});
    const files: Record<number, CardPicture | null> = {};
    for (const i of cards.keys()) {
      const f = found[i];
      // A photo that can't be downloaded leaves its scene painted.
      files[i] = f ? await stockApi.fetch(f.items[f.at].id).then((x) => ({ path: x.path, credit: x.credit }), () => null) : null;
    }
    return withPictures(cards, [], files);
  }, [behind, cards, own, found]);

  return { cards, look, setLook, behind, own, found, searching, asking, choose, allow, another, finished };
}

function OwnPhoto(p: { path: string }) {
  const thumbs = useThumbs(p.path, 0);
  const frame = thumbs?.frames[0];
  return frame ? <canvas width={frame.width} height={frame.height} ref={(c) => c?.getContext("2d")?.putImageData(frame, 0, 0)} aria-hidden /> : null;
}

function OnlinePhoto(p: { item: StockItem }) {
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
  return src ? <img src={src} alt="" /> : null;
}

/** A small picture of one scene, beside its line. A photo found online can be swapped by pressing it. */
export function SceneTile(p: { scene: SceneLookState; card: number; disabled: boolean }) {
  const t = useT();
  const { cards, look, behind, own, found } = p.scene;
  const icon = cards[p.card]?.icon;
  const f = behind === "online" ? found[p.card] : undefined;
  const photo = behind === "own" && own.length ? <OwnPhoto path={own[p.card % own.length]} /> : f ? <OnlinePhoto item={f.items[f.at]} /> : null;
  const inside = photo ?? (icon ? <IconArt name={icon} colour={CARD_LOOKS[look].accent} size={20} /> : null);
  const style = { background: cardCss(look) };
  if (!f || f.items.length < 2) return <span className="scene-tile" style={style} data-testid="scene-tile" data-photo={!!photo || undefined}>{inside}</span>;
  return (
    <button className="scene-tile" style={style} onClick={() => p.scene.another(p.card)} disabled={p.disabled} aria-label={t("ideaChatAnotherPhoto")} title={t("ideaChatAnotherPhoto")} data-testid="scene-tile" data-photo>
      {inside}
    </button>
  );
}

/** Choosing the colours and what is behind the words. */
export function SceneLookPicker(p: { scene: SceneLookState; disabled: boolean }) {
  const t = useT();
  const { lang } = useLang();
  const s = p.scene;
  const ways: Behind[] = offered("home-stock") ? ["painted", "own", "online"] : ["painted", "own"];
  return (
    <>
      <div className="chat-chips" role="radiogroup" aria-label={t("ideaChatColours")}>
        <span className="field-label">{t("ideaChatColours")}</span>
        {CARD_LOOKS.map((_, i) => (
          <button key={i} role="radio" aria-checked={s.look === i} aria-label={t("ideaBgN", { n: num(lang, i + 1) })} className={s.look === i ? "look-dot on" : "look-dot"} style={{ background: cardCss(i) }} disabled={p.disabled} onClick={() => s.setLook(i)} data-testid="scene-look" />
        ))}
      </div>
      <div className="chat-chips" role="radiogroup" aria-label={t("ideaChatBehind")}>
        <span className="field-label">{t("ideaChatBehind")}</span>
        {ways.map((w) => (
          <button key={w} role="radio" aria-checked={s.behind === w} className={s.behind === w ? "chip on" : "chip"} disabled={p.disabled} onClick={() => s.choose(w)} data-testid={`scene-behind-${w}`}>
            {t(w === "painted" ? "ideaChatPainted" : w === "own" ? "ideaChatOwnPhotos" : "ideaChatOnline")}
          </button>
        ))}
      </div>
      {s.asking && (
        <div className="scene-ask" data-testid="scene-online-ask">
          <p className="panel-note">{t("ideaChatOnlineAsk")}</p>
          <button className="soft" onClick={s.allow} data-testid="scene-online-allow">
            {t("ideaChatOnlineAllow")}
          </button>
        </div>
      )}
      {s.behind === "online" && <p className="panel-note">{t(s.searching ? "nfStockSearching" : "ideaChatOnlineNote")}</p>}
    </>
  );
}
