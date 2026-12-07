import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { useT, type Key } from "../i18n";
import { MAX_PLUGINS, newParticles, paramStep, particlesAt, pluginValues, pluginsFor, withPluginValue } from "../advancedMath";
import { useDismiss } from "../hooks";
import { pickFile } from "../pick";
import { PARTICLE_KINDS, groupOf, type Asset, type Clip, type Command, type Id, type Particles, type PluginInfo, type PluginUse, type Snapshot, type Time } from "../types";
import { MoreOptions } from "./MoreOptions";

type ParticlesProps = { particles: Particles[]; playhead: Time; end: Time; onRun: (c: Command) => Promise<void> | void };
type PluginsProps = { clip: Clip | null; asset: Asset | undefined; onRun: (c: Command) => Promise<void> | void; onError: (e: unknown) => void };
type GroupProps = { selected: Clip[]; snap: Snapshot; update: (s: Snapshot) => void; onError: (e: unknown) => void; onPicked: (ids: Id[]) => void };

/** "Effects": one button for the rarer picture tools, so the tool bar stays
 * one row on small windows. Particles and Plugins are tabs; Group or
 * Ungroup acts on the clips picked on the timeline. */
export function EffectsControl(p: { particles: ParticlesProps; plugins: PluginsProps; group: GroupProps }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const [tab, setTab] = useState<"particles" | "plugins">("particles");
  const box = useRef<HTMLDivElement>(null);
  useDismiss(open, box, () => setOpen(false));
  const shown = tab === "plugins" && !p.plugins.clip ? "particles" : tab;
  const busy = !!particlesAt(p.particles.particles, p.particles.playhead) || !!p.plugins.clip?.plugins?.length;
  return (
    <div className="volume" ref={box}>
      <button className={open || busy ? "soft icon-text active" : "soft icon-text"} onClick={() => setOpen((o) => !o)} title={t("effectsHint")} aria-expanded={open} data-testid="effects">
        <b className="glyph" aria-hidden>✦</b>
        <span>{t("effects")}</span>
      </button>
      {open && (
        <div className="volume-pop effects-pop" role="dialog" aria-label={t("effects")} data-testid="effects-pop">
          <div className="tabs" role="tablist">
            <button role="tab" aria-selected={shown === "particles"} className={shown === "particles" ? "on" : ""} onClick={() => setTab("particles")} title={t("particlesHint")} data-testid="particles">
              {t("particles")}
            </button>
            <button role="tab" aria-selected={shown === "plugins"} className={shown === "plugins" ? "on" : ""} onClick={() => setTab("plugins")} disabled={!p.plugins.clip} title={t("pluginsHint")} data-testid="plugins">
              {t("plugins")}
            </button>
          </div>
          {shown === "particles" ? <ParticlesBody {...p.particles} /> : <PluginsBody {...p.plugins} />}
          <GroupButton {...p.group} />
        </div>
      )}
    </div>
  );
}

/** Particles: confetti, snow, sparkles over the picture from the playhead,
 * or the ones showing there changed. Each change is one undo step. */
function ParticlesBody(p: ParticlesProps) {
  const t = useT();
  const here = particlesAt(p.particles, p.playhead);
  const [amount, setAmount] = useState<number | null>(null);
  const [wind, setWind] = useState<number | null>(null);
  useEffect(() => {
    setAmount(null);
    setWind(null);
  }, [here?.id, here?.amount, here?.wind]);
  const edit = (change: Partial<Particles>) => here && p.onRun({ command: "editParticles", particles: { ...here, ...change } });
  return (
        <div className="effects-body" data-testid="particles-pop">
          <div className="field-label">{here ? t("particlesHere") : t("particlesAdd")}</div>
          <div className="chips">
            {PARTICLE_KINDS.map((k) => (
              <button
                key={k}
                className={here?.kind === k ? "chip on" : "chip"}
                onClick={() => (here ? edit({ kind: k }) : p.onRun({ command: "addParticles", particles: newParticles(`particles-${Date.now()}`, k, p.playhead, p.end) }))}
                data-particles={k}
              >
                {t(`particles_${k}` as Key)}
              </button>
            ))}
          </div>
          {here && (
            <MoreOptions id="particles" hint="particlesMoreHint">
              <label className="motion-row">
                <span>{t("particlesAmount")}</span>
                <input type="range" min={0} max={1} step={0.05} dir="ltr" value={amount ?? here.amount} onChange={(e) => setAmount(Number(e.target.value))} onPointerUp={() => amount !== null && edit({ amount })} onKeyUp={() => amount !== null && edit({ amount })} data-testid="particles-amount" />
              </label>
              <label className="motion-row">
                <span>{t("particlesWind")}</span>
                <input type="range" min={-1} max={1} step={0.05} dir="ltr" value={wind ?? here.wind ?? 0} onChange={(e) => setWind(Number(e.target.value))} onPointerUp={() => wind !== null && edit({ wind })} onKeyUp={() => wind !== null && edit({ wind })} data-testid="particles-wind" />
              </label>
              <button className="ghost" onClick={() => edit({ seed: Math.floor(Math.random() * 1e6) })} data-testid="particles-reshuffle">
                {t("particlesReshuffle")}
              </button>
            </MoreOptions>
          )}
          {here && (
            <button className="ghost" onClick={() => p.onRun({ command: "removeParticles", id: here.id })} data-testid="particles-remove">
              {t("particlesRemove")}
            </button>
          )}
          <p className="panel-note">{t("particlesNote")}</p>
        </div>
  );
}

/** Plugins for one clip: effects made by anyone, run sealed off from the
 * rest of the computer. Sound ones for clips with sound, picture ones for
 * clips with a picture. Each change is one undo step. */
function PluginsBody(p: PluginsProps) {
  const t = useT();
  const [all, setAll] = useState<PluginInfo[]>([]);
  const [draft, setDraft] = useState<Record<string, number>>({});
  const [installed, setInstalled] = useState<string | null>(null);
  const { onError } = p;
  useEffect(() => {
    api.listPlugins().then(setAll).catch(onError);
  }, [onError]);
  const used = p.clip?.plugins ?? [];
  const key = JSON.stringify(used);
  useEffect(() => setDraft({}), [key]);
  const set = (plugins: PluginUse[]) => p.clip && p.onRun({ command: "setPlugins", clips: [p.clip.id], plugins });
  const hasPicture = !!p.asset && (p.asset.kind !== "audio" || !!groupOf(p.asset));
  const hasSound = !!p.asset && (p.asset.hasAudio || !!groupOf(p.asset));
  const offered = pluginsFor(all, hasPicture, hasSound);
  const info = (id: string) => all.find((x) => x.id === id);

  async function install() {
    try {
      const picked = await pickFile({ filters: [{ name: t("pluginFile"), extensions: ["json"] }] });
      if (!picked) return;
      const m = await api.installPlugin(picked);
      setInstalled(m.name);
      setAll(await api.listPlugins());
    } catch (e) {
      onError(e);
    }
  }

  return (
        <div className="effects-body" data-testid="plugins-pop">
          {used.map((u, i) => {
            const m = info(u.id);
            if (!m) return (
              <div key={i} className="colour-step off" data-plugin={i}>
                <span>{t("pluginMissing", { id: u.id })}</span>
                <button className="ghost" onClick={() => set(used.filter((_, j) => j !== i))} data-plugin-remove={i}>{t("stepRemove")}</button>
              </div>
            );
            const values = pluginValues(m, u);
            return (
              <div key={i} className={u.off ? "colour-step off" : "colour-step"} data-plugin={i}>
                <div className="colour-step-head">
                  <span className="colour-step-name">{m.name}</span>
                  <button className="ghost" onClick={() => set(used.map((x, j) => (j === i ? { ...x, off: !x.off || undefined } : x)))} data-plugin-toggle={i}>
                    {u.off ? t("stepTurnOn") : t("stepTurnOff")}
                  </button>
                  <button className="ghost" onClick={() => set(used.filter((_, j) => j !== i))} data-plugin-remove={i}>{t("stepRemove")}</button>
                </div>
                {m.params.map((param, j) => {
                  const v = draft[`${i}:${j}`] ?? values[j];
                  const commit = () => draft[`${i}:${j}`] !== undefined && set(used.map((x, k) => (k === i ? withPluginValue(m, x, j, draft[`${i}:${j}`]) : x)));
                  return (
                    <label key={param.id} className="motion-row">
                      <span>{param.name}</span>
                      <input type="range" min={param.min} max={param.max} step={paramStep(param.min, param.max)} value={v} dir="ltr" onChange={(e) => setDraft((d) => ({ ...d, [`${i}:${j}`]: Number(e.target.value) }))} onPointerUp={commit} onKeyUp={commit} onBlur={commit} data-plugin-param={`${i}:${j}`} />
                      <span className="motion-value" dir="ltr">{Math.round(v * 100) / 100}</span>
                    </label>
                  );
                })}
              </div>
            );
          })}
          {used.length < MAX_PLUGINS && (
            <>
              <div className="field-label">{t("pluginAdd")}</div>
              <div className="chips">
                {offered.map((m) => (
                  <button key={m.id} className="chip" title={m.description} onClick={() => set([...used, { id: m.id }])} data-plugin-add={m.id}>
                    {m.name}
                    <span className="chip-note">{m.kind === "audio" ? t("pluginSound") : t("pluginPicture")}</span>
                  </button>
                ))}
              </div>
            </>
          )}
          <MoreOptions id="plugins" label="pluginMore" hint="pluginMoreHint">
            <button className="soft" onClick={install} data-testid="plugin-install">{t("pluginInstall")}</button>
            {installed && <p className="panel-note" data-testid="plugin-installed">{t("pluginInstalled", { name: installed })}</p>}
            <p className="panel-note">{t("pluginSafe")}</p>
          </MoreOptions>
        </div>
  );
}

/** "Group" folds the selected clips into one nested clip (coloured, moved
 * and trimmed as one); on a group, "Ungroup" opens it back out. */
function GroupButton(p: GroupProps) {
  const t = useT();
  const one = p.selected.length === 1 ? p.selected[0] : null;
  const isGroup = !!one && !!groupOf(p.snap.timeline.assets[one.asset]);
  const [busy, setBusy] = useState(false);
  async function go() {
    setBusy(true);
    try {
      if (isGroup && one) {
        const before = new Set(p.snap.timeline.tracks.flatMap((tr) => tr.clips.map((c) => c.id)));
        const s = await api.ungroup(one.id);
        p.update(s);
        p.onPicked(s.timeline.tracks.flatMap((tr) => tr.clips.map((c) => c.id)).filter((id) => !before.has(id)));
      } else {
        const before = new Set(p.snap.timeline.tracks.flatMap((tr) => tr.clips.map((c) => c.id)));
        const s = await api.groupClips(p.selected.map((c) => c.id));
        p.update(s);
        p.onPicked(s.timeline.tracks.flatMap((tr) => tr.clips.map((c) => c.id)).filter((id) => !before.has(id)));
      }
    } catch (e) {
      p.onError(e);
    } finally {
      setBusy(false);
    }
  }
  return (
    <button className="soft icon-text keep-label effects-group" disabled={busy || p.selected.length === 0} onClick={go} title={isGroup ? t("ungroupHint") : t("groupHint")} data-testid={isGroup ? "ungroup" : "group"}>
      <b className="glyph" aria-hidden>{isGroup ? "⊟" : "⊞"}</b>
      <span>{isGroup ? t("ungroup") : t("group")}</span>
    </button>
  );
}
