import { useEffect, useRef, useState } from "react";
import { api, type StageCatalogue } from "../api";
import { useLang, useT, type Key } from "../i18n";
import { pickFile } from "../pick";
import { addGesture, editFigure, freeId, giveVoice, newSceneSpan, spread, stageAt, voiceClipAt } from "../stageMath";
import { TICKS_PER_SECOND } from "../types";
import type { CameraMove, Command, Figure, FigureKind, FigureLook, Gesture, HairStyle, HeadCover, Prop, Shot, Snapshot, Stage, StageStyle, Time } from "../types";
import { MoreOptions } from "./MoreOptions";
import { PersonIcon } from "./Icons";

const KINDS: FigureKind[] = ["woman", "man", "girl", "boy", "robot"];
const HAIRS: HairStyle[] = ["short", "long", "bun", "curly", "ponytail", "bald"];
const COVERS: HeadCover[] = ["none", "hijab", "ghutra", "cap"];
const GESTURES: Gesture[] = ["wave", "point", "nod", "shrug", "think", "cheer", "thumbsUp"];
const SHOTS: Shot[] = ["close", "medium", "wide"];
const CAMERAS: CameraMove[] = ["still", "drift", "orbit", "pushIn"];
const PICTURES = ["png", "jpg", "jpeg", "webp"];
const MOVIES = ["mp4", "mov", "m4v", "webm", "mkv"];
const MODELS = ["glb", "gltf", "vrm"];

/** Side panel for 3D scenes. Chat first: one box that understands plain
 * words, then ready scenes to start from, then simple pickers (swatches and
 * chips) for anyone who wants to change a part by hand. Every change is one
 * undo step, made with the same commands Ask Qassa uses. */
export function StagePanel(p: {
  snap: Snapshot;
  playhead: Time;
  onRun: (c: Command) => Promise<unknown>;
  onSeek: (t: Time) => void;
  onError: (e: unknown) => void;
  onClose: () => void;
}) {
  const t = useT();
  const { lang } = useLang();
  const tl = p.snap.timeline;
  const [cat, setCat] = useState<StageCatalogue | null>(null);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [who, setWho] = useState<string | null>(null);
  const [consent, setConsent] = useState(false);
  const [lastId, setLastId] = useState<string | null>(null);
  const alive = useRef(true);

  useEffect(() => {
    alive.current = true;
    api.stageCatalogue().then((c) => alive.current && setCat(c)).catch(p.onError);
    return () => {
      alive.current = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // The scene being changed: the one at the playhead, else the one just made.
  const stage = stageAt(tl, p.playhead) ?? (tl.stages ?? []).find((s) => s.id === lastId);
  const figure = stage?.figures.find((f) => f.id === who) ?? stage?.figures[0];
  const name = (n: { en: string; ar: string }) => (lang === "ar" ? n.ar : n.en);

  async function save(next: Stage, isNew = false) {
    setBusy(true);
    try {
      await p.onRun(isNew ? { command: "addStage", stage: next } : { command: "editStage", stage: next });
      setLastId(next.id);
      if (isNew) p.onSeek(next.start);
    } catch (e) {
      p.onError(e);
    } finally {
      if (alive.current) setBusy(false);
    }
  }
  const change = (f: (s: Stage) => Stage) => stage && save(f(stage));
  const changeFigure = (f: (x: Figure) => Figure) => stage && figure && save(editFigure(stage, figure.id, f));
  const changeLook = (l: Partial<FigureLook>) => changeFigure((x) => ({ ...x, look: { ...x.look, ...l, fromPhoto: l.fromPhoto ?? x.look.fromPhoto } }));

  async function ask() {
    const words = text.trim();
    if (!words) return;
    setBusy(true);
    setNote(null);
    try {
      const span = newSceneSpan(tl, p.playhead);
      const id = stage?.id ?? (await api.newId("stage"));
      const r = await api.stageUnderstand(words, stage ?? null, id, span.at, span.seconds);
      const next = stage ? r.stage : giveVoice(r.stage, voiceClipAt(tl, r.stage.start));
      if (r.changed || !stage) await save(next, !stage);
      setNote(r.unknown.length ? t("chatNote:sceneUnknown", { words: r.unknown.join(", ") }) : t(stage ? "chatNote:sceneChanged" : "chatNote:sceneMade"));
      setText("");
    } catch (e) {
      p.onError(e);
    } finally {
      if (alive.current) setBusy(false);
    }
  }

  async function ready(readyId: string) {
    try {
      const span = stage ? { at: stage.start, seconds: stage.duration / TICKS_PER_SECOND } : newSceneSpan(tl, p.playhead);
      const id = stage?.id ?? (await api.newId("stage"));
      let next = await api.stageReadyScene(readyId, id, span.at, span.seconds);
      if (stage) next = { ...next, start: stage.start, duration: stage.duration };
      // Keep the voice the old scene's first speaker had.
      next = giveVoice(next, stage?.figures.find((f) => f.voice)?.voice ?? voiceClipAt(tl, next.start));
      await save(next, !stage);
    } catch (e) {
      p.onError(e);
    }
  }

  function addFigure(look: FigureLook, figName?: string) {
    if (!stage) return;
    const id = freeId("f", stage.figures.map((f) => f.id));
    setWho(id);
    return save(spread({ ...stage, figures: [...stage.figures, { id, name: figName, look }] }));
  }

  async function fromPhoto() {
    if (!stage || !consent) return;
    const path = await pickFile({ filters: [{ name: t("stagePictures"), extensions: [...PICTURES, ...MOVIES] }] });
    if (!path) return;
    setBusy(true);
    setNote(t("stagePhotoBusy"));
    try {
      const movie = MOVIES.some((x) => path.toLowerCase().endsWith(`.${x}`));
      const look = await api.stageFromPhoto(path, figure?.look.kind ?? "woman", movie ? 1 : null);
      if (figure && !figure.look.fromPhoto && stage.figures.length === 1) {
        await save(editFigure(stage, figure.id, (x) => ({ ...x, look })));
      } else {
        await addFigure(look);
      }
      setNote(t("stagePhotoLabel"));
    } catch (e) {
      setNote(null);
      p.onError(e);
    } finally {
      if (alive.current) setBusy(false);
    }
  }

  async function addProp(kind: string, extra: Partial<Prop> = {}) {
    if (!stage) return;
    const id = freeId("p", stage.props.map((x) => x.id));
    await save({ ...stage, props: [...stage.props, { id, kind, ...extra }] });
  }

  async function productPhoto() {
    const path = await pickFile({ filters: [{ name: t("stagePictures"), extensions: PICTURES }] });
    if (path) await addProp("productBox", { image: path, spin: true });
  }

  async function model() {
    const path = await pickFile({ filters: [{ name: t("stageModels"), extensions: MODELS }] });
    if (!path) return;
    try {
      await api.stageCheckModel(path);
      await addProp("model", { model: path, depth: 0.3 });
    } catch (e) {
      p.onError(e);
    }
  }

  async function backdrop() {
    const path = await pickFile({ filters: [{ name: t("stagePictures"), extensions: PICTURES }] });
    if (path) await change((s) => ({ ...s, backdrop: path }));
  }

  async function blender() {
    if (!stage) return;
    try {
      const file = await api.stageOpenInBlender(stage.id, p.playhead);
      setNote(t("stageBlenderOpened", { file }));
    } catch (e) {
      p.onError(e);
    }
  }

  const sceneTime = stage ? Math.max(0, p.playhead - stage.start) : 0;
  const voices = tl.tracks.filter((tr) => tr.kind === "audio").flatMap((tr) => tr.clips);
  const chips = <V extends string>(values: V[], on: V | undefined, key: (v: V) => Key, pick: (v: V) => void, label: Key) => (
    <div className="chips" role="radiogroup" aria-label={t(label)}>
      {values.map((v) => (
        <button key={v} className={on === v ? "chip on" : "chip"} role="radio" aria-checked={on === v} onClick={() => pick(v)} disabled={busy} data-value={v}>
          {t(key(v))}
        </button>
      ))}
    </div>
  );
  const swatches = (colours: string[], on: string | undefined, pick: (c: string) => void, label: Key) => (
    <div className="swatches" role="radiogroup" aria-label={t(label)}>
      {colours.map((c) => (
        <button
          key={c}
          className={on?.toLowerCase() === c.toLowerCase() ? "swatch on" : "swatch"}
          style={{ background: c }}
          role="radio"
          aria-checked={on?.toLowerCase() === c.toLowerCase()}
          aria-label={c}
          onClick={() => pick(c)}
          disabled={busy}
        />
      ))}
      <input type="color" className="swatch-custom" value={on ?? "#888888"} onChange={(e) => pick(e.target.value)} aria-label={t(label)} disabled={busy} />
    </div>
  );

  return (
    <aside className="side-panel stage-panel" data-testid="stage-panel" aria-label={t("scene3d")}>
      <div className="panel-head">
        <span className="panel-title icon-text">
          <PersonIcon />
          {t("scene3d")}
        </span>
        <button className="ghost icon-only" onClick={p.onClose} title={t("close")}>
          ✕
        </button>
      </div>
      <div className="panel-body">
        <p className="panel-note">{t("stageIntro")}</p>
        <form
          className="stage-ask"
          onSubmit={(e) => {
            e.preventDefault();
            void ask();
          }}
        >
          <textarea
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder={t("stageAskPlaceholder")}
            rows={2}
            dir="auto"
            data-testid="stage-ask"
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                void ask();
              }
            }}
          />
          <button className="primary" type="submit" disabled={busy || !text.trim()} data-testid="stage-ask-go">
            {t("stageAskGo")}
          </button>
        </form>
        {note && (
          <p className="panel-note" role="status" data-testid="stage-note">
            {note}
          </p>
        )}

        <div className="field-label">{t("stageReady")}</div>
        <p className="panel-note">{t("stageReadyHint")}</p>
        <div className="stage-ready" role="list">
          {cat?.scenes.map((s) => (
            <button key={s.id} role="listitem" className="style-pick" onClick={() => ready(s.id)} disabled={busy} data-scene={s.id}>
              <span className="style-name">{name(s)}</span>
              <span className="style-fits">{lang === "ar" ? s.useAr : s.useEn}</span>
            </button>
          ))}
        </div>

        {!stage ? (
          <p className="panel-note">{t("stageNone")}</p>
        ) : (
          <div className="stage-card" data-testid="stage-card">
            <div className="field-label">{t("stageThis")}</div>

            <div className="field-label">{t("stageCharacters")}</div>
            <div className="chips">
              {stage.figures.map((f, i) => (
                <button key={f.id} className={figure?.id === f.id ? "chip on" : "chip"} onClick={() => setWho(f.id)} data-figure={f.id}>
                  {f.name || `${t(`kind_${f.look.kind ?? "woman"}` as Key)} ${i + 1}`}
                </button>
              ))}
              {cat && stage.figures.length < 6 && (
                <select
                  className="chip"
                  value=""
                  onChange={(e) => {
                    const r = cat.figures.find((x) => x.id === e.target.value);
                    if (r) void addFigure(r.look, name(r));
                  }}
                  aria-label={t("stageAddCharacter")}
                  disabled={busy}
                  data-testid="stage-add-figure"
                >
                  <option value="">+ {t("stageAddCharacter")}</option>
                  {cat.figures.map((r) => (
                    <option key={r.id} value={r.id}>
                      {name(r)}
                    </option>
                  ))}
                </select>
              )}
            </div>

            {figure && cat && (
              <div className="stage-figure" data-testid="stage-figure">
                <div className="field-label">{t("stageMoves")}</div>
                <p className="panel-note">{t("stageMovesHint")}</p>
                {chips(GESTURES, undefined, (g) => `gesture_${g}` as Key, (g) => void save(addGesture(stage, figure.id, g, sceneTime)), "stageMoves")}

                <div className="field-label">{t("stageVoice")}</div>
                <select
                  value={figure.voice ?? ""}
                  onChange={(e) => changeFigure((x) => ({ ...x, voice: e.target.value || null }))}
                  disabled={busy}
                  data-testid="stage-voice"
                >
                  <option value="">{t("stageVoiceNone")}</option>
                  {voices.map((c) => (
                    <option key={c.id} value={c.id}>
                      {tl.assets[c.asset]?.path.split(/[\\/]/).pop() ?? c.id}
                    </option>
                  ))}
                </select>
                {voices.length === 0 && <p className="panel-note">{t("stageVoiceTip")}</p>}

                <div className="field-label">{t("stageKind")}</div>
                {chips(KINDS, figure.look.kind ?? "woman", (k) => `kind_${k}` as Key, (k) => changeLook({ kind: k }), "stageKind")}
                {figure.look.kind !== "robot" && (
                  <>
                    <div className="field-label">{t("stageSkin")}</div>
                    {swatches(cat.skins, figure.look.skin, (c) => changeLook({ skin: c }), "stageSkin")}
                    <div className="field-label">{t("stageCover")}</div>
                    {chips(COVERS, figure.look.cover ?? "none", (c) => `cover_${c}` as Key, (c) => changeLook({ cover: c }), "stageCover")}
                    {(figure.look.cover ?? "none") === "none" || figure.look.cover === "cap" ? (
                      <>
                        <div className="field-label">{t("stageHair")}</div>
                        {chips(HAIRS, figure.look.hair ?? "short", (h) => `hair_${h}` as Key, (h) => changeLook({ hair: h }), "stageHair")}
                        {swatches(cat.hairs, figure.look.hairColour, (c) => changeLook({ hairColour: c }), "stageHair")}
                      </>
                    ) : (
                      swatches(cat.cloths, figure.look.coverColour ?? "#ffffff", (c) => changeLook({ coverColour: c }), "stageCover")
                    )}
                  </>
                )}
                <div className="field-label">{t("stageClothes")}</div>
                {swatches(cat.cloths, figure.look.top, (c) => changeLook({ top: c }), "stageClothes")}
                <div className="chips">
                  {(["glasses", "beard", "robe"] as const).map((k) => (
                    <button
                      key={k}
                      className={figure.look[k] ? "chip on" : "chip"}
                      aria-pressed={!!figure.look[k]}
                      onClick={() => changeLook({ [k]: !figure.look[k] })}
                      disabled={busy || (k === "beard" && figure.look.kind !== "man")}
                    >
                      {t(k === "glasses" ? "stageGlasses" : k === "beard" ? "stageBeard" : "stageRobe")}
                    </button>
                  ))}
                </div>
                {stage.figures.length > 1 && (
                  <button className="ghost" onClick={() => save(spread({ ...stage, figures: stage.figures.filter((f) => f.id !== figure.id) }))} disabled={busy}>
                    {t("stageRemoveCharacter")}
                  </button>
                )}
              </div>
            )}
            {stage.figures.length === 0 && cat && (
              <button onClick={() => addFigure(cat.figures[0].look, name(cat.figures[0]))} disabled={busy}>
                + {t("stageAddCharacter")}
              </button>
            )}

            <div className="stage-photo">
              <div className="field-label">{t("stagePhotoTitle")}</div>
              <p className="panel-note">{t("stagePhotoNote")}</p>
              <label className="switch">
                <input type="checkbox" checked={consent} onChange={(e) => setConsent(e.target.checked)} data-testid="stage-consent" />
                <span>{t("stagePhotoConsent")}</span>
              </label>
              <button onClick={fromPhoto} disabled={busy || !consent} data-testid="stage-photo">
                {t("stagePhotoPick")}
              </button>
            </div>

            <div className="field-label">{t("stagePlace")}</div>
            <div className="chips" role="radiogroup" aria-label={t("stagePlace")}>
              <button className={stage.place === "" ? "chip on" : "chip"} role="radio" aria-checked={stage.place === ""} onClick={() => change((s) => ({ ...s, place: "" }))} disabled={busy} data-value="">
                {t("stageOverVideo")}
              </button>
              {cat?.places.map((pl) => (
                <button key={pl.id} className={stage.place === pl.id ? "chip on" : "chip"} role="radio" aria-checked={stage.place === pl.id} onClick={() => change((s) => ({ ...s, place: pl.id }))} disabled={busy} data-value={pl.id}>
                  {name(pl)}
                </button>
              ))}
            </div>

            <div className="field-label">{t("stageStyle")}</div>
            {chips<StageStyle>(cat?.styles ?? [], stage.style ?? "cartoon", (s) => `style_${s}` as Key, (s) => change((x) => ({ ...x, style: s })), "stageStyle")}

            <div className="field-label">{t("stageObjects")}</div>
            <div className="chips">
              {stage.props.map((pr) => (
                <button key={pr.id} className="chip" title={t("stageRemoveObject")} onClick={() => change((s) => ({ ...s, props: s.props.filter((x) => x.id !== pr.id) }))} disabled={busy} data-prop={pr.id}>
                  {pr.kind === "model" ? (pr.model?.split(/[\\/]/).pop() ?? "3D") : name(cat?.props.find((x) => x.id === pr.kind) ?? { en: pr.kind, ar: pr.kind })} ✕
                </button>
              ))}
              {cat && (
                <select className="chip" value="" onChange={(e) => e.target.value && void addProp(e.target.value)} aria-label={t("stageAddObject")} disabled={busy} data-testid="stage-add-prop">
                  <option value="">+ {t("stageAddObject")}</option>
                  {cat.props.map((x) => (
                    <option key={x.id} value={x.id}>
                      {name(x)}
                    </option>
                  ))}
                </select>
              )}
            </div>
            <button className="ghost" onClick={productPhoto} disabled={busy} data-testid="stage-product">
              {t("stageProductPhoto")}
            </button>

            <MoreOptions id="stage" hint="stageMoreHint">
              <div className="field-label">{t("stageShot")}</div>
              {chips(SHOTS, stage.shot ?? "medium", (s) => `shot_${s}` as Key, (s) => change((x) => ({ ...x, shot: s })), "stageShot")}
              <div className="field-label">{t("stageCamera")}</div>
              {chips(CAMERAS, stage.camera ?? "drift", (c) => `camera_${c}` as Key, (c) => change((x) => ({ ...x, camera: c })), "stageCamera")}
              {stage.place !== "" && (
                <>
                  <div className="field-label">{t("stageTint")}</div>
                  {swatches(cat?.cloths ?? [], stage.tint ?? undefined, (c) => change((x) => ({ ...x, tint: c })), "stageTint")}
                </>
              )}
              <div className="field-label">{t("stageBackdrop")}</div>
              <div className="chips">
                <button className="chip" onClick={backdrop} disabled={busy}>
                  {t("stageBackdropPick")}
                </button>
                {stage.backdrop && (
                  <button className="chip" onClick={() => change((x) => ({ ...x, backdrop: null }))} disabled={busy}>
                    {t("stageBackdropClear")}
                  </button>
                )}
              </div>
              {stage.place === "" && !stage.backdrop && (
                <label className="field">
                  <span className="field-label">{t("stageSize")}</span>
                  <input type="range" min={0.2} max={1} step={0.05} value={stage.size} onChange={(e) => change((x) => ({ ...x, size: Number(e.target.value) }))} disabled={busy} />
                </label>
              )}
              <button className="ghost" onClick={model} disabled={busy} data-testid="stage-model">
                {t("stageModel")}
              </button>
              {cat?.blender && (
                <>
                  <p className="panel-note">{t("stageBlenderNote", { where: cat.blender })}</p>
                  <button className="ghost" onClick={blender} disabled={busy} data-testid="stage-blender">
                    {t("stageBlender")}
                  </button>
                </>
              )}
              <button className="ghost danger" onClick={() => p.onRun({ command: "removeStage", id: stage.id }).catch(p.onError)} disabled={busy} data-testid="stage-remove">
                {t("stageRemove")}
              </button>
            </MoreOptions>
          </div>
        )}
      </div>
    </aside>
  );
}
