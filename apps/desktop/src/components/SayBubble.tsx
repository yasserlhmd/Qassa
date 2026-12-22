import type { ReactNode } from "react";
import type { SayTurn } from "../chatTurns";
import { Mark } from "./Logo";

/** What the person said and Qassa's answer in words, with whatever goes under it. */
export function SayBubble(p: { turn: SayTurn; pulse?: boolean; children?: ReactNode }) {
  return (
    <>
      {p.turn.request && (
        <div className="chat-me" dir="auto">
          {p.turn.request}
        </div>
      )}
      <div className="chat-answer">
        <Mark size={24} />
        <div className="chat-qassa chat-say" data-testid="chat-answer">
          <p className={p.pulse ? "chat-text chat-thinking" : "chat-text"} dir="auto" data-testid="chat-said">
            {p.turn.text}
          </p>
          {p.children}
        </div>
      </div>
    </>
  );
}
