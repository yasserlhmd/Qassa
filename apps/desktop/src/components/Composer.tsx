import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import { MODES, type Mode } from "../agents";
import { useDismiss } from "../hooks";
import { useT, type Key } from "../i18n";
import { slashMatches } from "../replyMath";
import { fileName } from "../types";
import { PlusIcon, SendIcon, StopIcon } from "./Icons";

/** Something the "+" menu can add or start. */
export interface AddItem {
  id: string;
  icon: ReactNode;
  label: string;
  go: () => void;
  ai?: boolean;
}

/** One "/" command. */
export interface SlashItem {
  id: string;
  label: string;
  go: () => void;
}

const MODE_NAME: Record<Mode, Key> = { plan: "vibeModePlan", action: "vibeModeAction", debug: "vibeModeDebug" };

/** The message box, the same on the opening screen and beside a video:
 * words, clips waiting to go with them, "+" for everything that can be
 * added, "/" for every command, and how Qassa should work. */
export function Composer(p: {
  value: string;
  onChange: (v: string) => void;
  onSend: () => void;
  placeholder: string;
  mode: Mode;
  onMode: (m: Mode) => void;
  /** Modes that make sense here (the opening screen has nothing to debug). */
  modes?: readonly Mode[];
  working?: boolean;
  /** Stops the work that is running now. */
  onStop?: () => void;
  files?: string[];
  onDropFile?: (path: string) => void;
  add: AddItem[];
  slash: SlashItem[];
  sendLabel?: string;
  autoFocus?: boolean;
  input?: RefObject<HTMLTextAreaElement | null>;
  hint?: string;
}) {
  const t = useT();
  const own = useRef<HTMLTextAreaElement>(null);
  const input = p.input ?? own;
  const [adding, setAdding] = useState(false);
  const addBox = useRef<HTMLSpanElement>(null);
  useDismiss(adding, addBox, () => setAdding(false));
  const [at, setAt] = useState(0);
  const [closed, setClosed] = useState(false);
  const found = useMemo(() => (closed ? [] : slashMatches(p.slash, p.value)), [closed, p.slash, p.value]);
  useEffect(() => {
    setAt(0);
    if (!p.value.startsWith("/")) setClosed(false);
  }, [p.value]);

  // The box grows with the words, up to a third of the window.
  useLayoutEffect(() => {
    const el = input.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, Math.max(96, window.innerHeight * 0.33))}px`;
  }, [p.value, input]);

  const ready = !p.working && (p.value.trim().length > 0 || (p.files?.length ?? 0) > 0);
  const pick = (i: SlashItem) => {
    p.onChange("");
    i.go();
    input.current?.focus();
  };

  return (
    <form
      className="composer"
      onSubmit={(e) => {
        e.preventDefault();
        if (ready) p.onSend();
      }}
      data-testid="composer"
    >
      {found.length > 0 && (
        <div className="slash-menu" role="listbox" aria-label={t("slashTitle")} data-testid="slash-menu">
          {found.map((i, n) => (
            <button
              type="button"
              key={i.id}
              role="option"
              aria-selected={n === at}
              className={n === at ? "slash-item on" : "slash-item"}
              onPointerEnter={() => setAt(n)}
              onClick={() => pick(i)}
              data-testid={`slash-${i.id}`}
            >
              <span>{i.label}</span>
              <bdi dir="ltr">/{i.id}</bdi>
            </button>
          ))}
        </div>
      )}
      {!!p.files?.length && (
        <div className="composer-files" data-testid="composer-files">
          {p.files.map((f) => (
            <span key={f} className="composer-file" data-testid="composer-file">
              <bdi>{fileName(f)}</bdi>
              <button type="button" className="ghost" onClick={() => p.onDropFile?.(f)} aria-label={t("vibeRemoveFile", { name: fileName(f) })}>
                ✕
              </button>
            </span>
          ))}
        </div>
      )}
      <textarea
        ref={input}
        dir={p.value ? "auto" : undefined}
        rows={1}
        value={p.value}
        placeholder={p.placeholder}
        aria-label={p.placeholder}
        autoFocus={p.autoFocus}
        onChange={(e) => p.onChange(e.target.value)}
        onKeyDown={(e) => {
          e.stopPropagation();
          // A letter still being composed (Arabic, Chinese keyboards) is not a send.
          if (e.nativeEvent.isComposing) return;
          if (found.length > 0) {
            if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              setAt((n) => (n + (e.key === "ArrowDown" ? 1 : found.length - 1)) % found.length);
              return;
            }
            if (e.key === "Escape") return setClosed(true);
            if (e.key === "Enter" || e.key === "Tab") {
              e.preventDefault();
              return pick(found[Math.min(at, found.length - 1)]);
            }
          }
          if (e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            if (ready) p.onSend();
          }
        }}
        data-testid="chat-input"
      />
      <div className="composer-row">
        <span className="volume composer-add" ref={addBox}>
          <button type="button" className="composer-plus" onClick={() => setAdding((o) => !o)} aria-expanded={adding} aria-haspopup="menu" aria-label={t("vibeAdd")} title={t("vibeAddHint")} data-testid="composer-add">
            <PlusIcon size={20} />
          </button>
          {adding && (
            <div className="volume-pop more-pop composer-pop" role="menu" data-testid="composer-menu">
              {p.add.map((i) => (
                <button
                  type="button"
                  key={i.id}
                  role="menuitem"
                  className="more-item composer-item"
                  onClick={() => {
                    setAdding(false);
                    i.go();
                  }}
                  data-testid={i.id}
                >
                  {i.icon}
                  <span>{i.label}</span>
                  {i.ai && <i className="ai-mark" title={t("aiMarkHint")} aria-label={t("aiMark")} />}
                </button>
              ))}
            </div>
          )}
        </span>
        <span className="composer-modes" role="radiogroup" aria-label={t("vibeModeGroup")}>
          {(p.modes ?? MODES).map((m) => (
            <button
              type="button"
              key={m}
              role="radio"
              aria-checked={p.mode === m}
              className={p.mode === m ? "composer-mode on" : "composer-mode"}
              onClick={() => p.onMode(m)}
              disabled={p.working}
              title={t(`modeHint_${m}` as Key)}
              data-testid={`mode-${m}`}
            >
              {t(MODE_NAME[m])}
            </button>
          ))}
        </span>
        <span className="grow" />
        {p.working && p.onStop ? (
          <button type="button" className="composer-send stop" onClick={p.onStop} aria-label={t("vibeStopNow")} title={t("vibeStopNow")} data-testid="composer-stop">
            <StopIcon size={20} />
          </button>
        ) : (
          <button type="submit" className="primary composer-send" disabled={!ready} aria-label={p.sendLabel ?? t("vibeSend")} title={p.sendLabel ?? t("vibeSend")} data-testid="chat-send">
            <SendIcon size={20} />
          </button>
        )}
      </div>
      {p.hint && (
        <p className="composer-hint" data-testid="mode-hint">
          {p.hint}
        </p>
      )}
    </form>
  );
}
