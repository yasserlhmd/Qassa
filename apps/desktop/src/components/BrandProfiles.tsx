import { useEffect, useState } from "react";
import { api } from "../api";
import { useT } from "../i18n";
import { profileLabel } from "../brandMath";
import type { Brand, BrandProfiles as Profiles, Snapshot } from "../types";
import { DEFAULT_BRAND } from "../types";

/** Chips for each brand the creator works for: switch with one click, add,
 * rename or delete. `apply` also puts the chosen brand on the open video. */
export function BrandProfiles(p: { brand: Brand; apply: boolean; onBrand: (b: Brand, snap: Snapshot) => void; onError: (e: unknown) => void }) {
  const t = useT();
  const [profiles, setProfiles] = useState<Profiles | null>(null);
  const [naming, setNaming] = useState(false);

  useEffect(() => {
    api.brandProfiles().then(setProfiles).catch(p.onError);
    // The list is read once; changes come back from each call.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  if (!profiles) return null;
  const active = profiles.list.find((x) => x.id === profiles.active) ?? null;

  async function choose(id: string) {
    try {
      const [next, snap] = await api.brandProfileUse(id, p.apply);
      setProfiles(next);
      const b = next.list.find((x) => x.id === id)?.brand;
      if (b) p.onBrand(b, snap);
    } catch (e) {
      p.onError(e);
    }
  }

  async function add() {
    try {
      const [next, snap] = await api.brandProfileSave("", "", { ...DEFAULT_BRAND }, p.apply);
      setProfiles(next);
      p.onBrand({ ...DEFAULT_BRAND }, snap);
      setNaming(true);
    } catch (e) {
      p.onError(e);
    }
  }

  async function rename(name: string) {
    setNaming(false);
    if (!active || name.trim() === active.name) return;
    try {
      const [next] = await api.brandProfileSave(active.id, name, p.brand, false);
      setProfiles(next);
    } catch (e) {
      p.onError(e);
    }
  }

  async function remove() {
    if (!active) return;
    try {
      const next = await api.brandProfileDelete(active.id);
      setProfiles(next);
      if (next.active) await choose(next.active);
    } catch (e) {
      p.onError(e);
    }
  }

  return (
    <div className="brand-profiles" data-testid="brand-profiles">
      <div className="field-label">{t("brandProfiles")}</div>
      <div className="chips" role="radiogroup" aria-label={t("brandProfiles")}>
        {profiles.list.map((x, i) => (
          <button
            key={x.id}
            role="radio"
            aria-checked={x.id === profiles.active}
            className={x.id === profiles.active ? "chip on brand-chip" : "chip brand-chip"}
            onClick={() => x.id !== profiles.active && choose(x.id)}
            data-profile={x.id}
          >
            <span className="brand-dot" style={{ background: x.brand.accent }} aria-hidden="true" />
            <bdi>{profileLabel(x, i, (n) => t("brandNumber", { n }))}</bdi>
          </button>
        ))}
        <button className="chip ghost" onClick={add} data-testid="brand-add">
          {t("brandAdd")}
        </button>
      </div>
      {active && (
        <div className="brand-profile-row">
          {naming ? (
            <input
              className="text-input"
              autoFocus
              defaultValue={active.name}
              maxLength={40}
              placeholder={t("brandNamePlaceholder")}
              aria-label={t("brandName")}
              data-testid="brand-name"
              onBlur={(e) => rename(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
            />
          ) : (
            <button className="link" onClick={() => setNaming(true)} data-testid="brand-rename">
              {t("brandRename")}
            </button>
          )}
          {profiles.list.length > 1 && (
            <button className="link danger" onClick={remove} data-testid="brand-delete">
              {t("brandDelete")}
            </button>
          )}
        </div>
      )}
    </div>
  );
}
