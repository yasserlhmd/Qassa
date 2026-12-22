// Small line icons (24x24, stroke uses the current text colour).
import type { ReactNode } from "react";

function Svg({ children, size = 20 }: { children: ReactNode; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

export const VolumeIcon = (p: { size?: number; muted?: boolean }) => (
  <Svg size={p.size}>
    <polygon points="4 9 8 9 13 5 13 19 8 15 4 15 4 9" />
    {p.muted ? (
      <>
        <line x1="17" y1="9" x2="22" y2="14" />
        <line x1="22" y1="9" x2="17" y2="14" />
      </>
    ) : (
      <path d="M16.5 8.5a5 5 0 0 1 0 7M19.5 5.5a9 9 0 0 1 0 13" />
    )}
  </Svg>
);
export const CaptionsIcon = (p: { size?: number }) => (
  <Svg {...p}>
    <rect x="3" y="5" width="18" height="14" rx="3" />
    <path d="M10 10.5a2 2 0 1 0 0 3M17 10.5a2 2 0 1 0 0 3" />
  </Svg>
);
export const TextIcon = (p: { size?: number }) => (
  <Svg {...p}>
    <path d="M4 6h16M4 11h16M4 16h10" />
    <path d="M17 15l3 3M20 15l-3 3" />
  </Svg>
);
export const PhoneIcon = (p: { size?: number }) => (
  <Svg {...p}>
    <rect x="7" y="2.5" width="10" height="19" rx="2.5" />
    <path d="M11 18.5h2" />
  </Svg>
);
export const PlayIcon = (p: { size?: number }) => (
  <Svg {...p}>
    <polygon points="7 4 20 12 7 20 7 4" fill="currentColor" />
  </Svg>
);
export const PauseIcon = (p: { size?: number }) => (
  <Svg {...p}>
    <rect x="6" y="4" width="4" height="16" rx="1" fill="currentColor" />
    <rect x="14" y="4" width="4" height="16" rx="1" fill="currentColor" />
  </Svg>
);
export const UndoIcon = () => (
  <Svg>
    <path d="M9 14 4 9l5-5" />
    <path d="M4 9h11a5 5 0 0 1 0 10h-3" />
  </Svg>
);
export const RedoIcon = () => (
  <Svg>
    <path d="m15 14 5-5-5-5" />
    <path d="M20 9H9a5 5 0 0 0 0 10h3" />
  </Svg>
);
export const ScissorsIcon = () => (
  <Svg>
    <circle cx="6" cy="6" r="3" />
    <circle cx="6" cy="18" r="3" />
    <path d="M20 4 8.1 15.9M14.5 14.5 20 20M8.1 8.1 12 12" />
  </Svg>
);
export const TrashIcon = () => (
  <Svg>
    <path d="M3 6h18M8 6V4h8v2M6 6l1 14h10l1-14" />
  </Svg>
);
export const PlusIcon = (p: { size?: number }) => (
  <Svg {...p}>
    <path d="M12 5v14M5 12h14" />
  </Svg>
);
export const BackIcon = () => (
  <Svg>
    <path d="m15 18-6-6 6-6" />
  </Svg>
);
export const ExportIcon = () => (
  <Svg>
    <path d="M12 3v12M7 8l5-5 5 5" />
    <path d="M5 15v4h14v-4" />
  </Svg>
);
export const CheckIcon = () => (
  <Svg size={16}>
    <path d="M5 12l5 5L20 7" />
  </Svg>
);
export const FilmIcon = (p: { size?: number }) => (
  <Svg size={p.size ?? 16}>
    <rect x="3" y="3" width="18" height="18" rx="2" />
    <path d="M7 3v18M17 3v18M3 8h4M3 16h4M17 8h4M17 16h4" />
  </Svg>
);
export const MusicIcon = (p: { size?: number }) => (
  <Svg size={p.size ?? 16}>
    <path d="M9 18V5l12-2v13" />
    <circle cx="6" cy="18" r="3" />
    <circle cx="18" cy="16" r="3" />
  </Svg>
);
export const FolderIcon = () => (
  <Svg size={16}>
    <path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
  </Svg>
);
/** A square, a circle and a triangle: ready-made pieces. */
export const LibraryIcon = (p: { size?: number }) => (
  <Svg {...p}>
    <rect x="3" y="3" width="8" height="8" rx="1.5" />
    <circle cx="17" cy="7" r="4" />
    <path d="M7 13.5l4.5 7.5h-9z" />
    <rect x="13" y="13" width="8" height="8" rx="4" />
  </Svg>
);
export const SparkIcon = (p: { size?: number }) => (
  <Svg {...p}>
    <path d="M12 3l1.8 4.7L18.5 9.5l-4.7 1.8L12 16l-1.8-4.7L5.5 9.5l4.7-1.8z" />
    <path d="M18.5 15.5l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8z" />
  </Svg>
);

export const TitleIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <rect x="3" y="4" width="18" height="16" rx="3" />
    <line x1="7" y1="9" x2="17" y2="9" />
    <line x1="12" y1="9" x2="12" y2="16" />
  </Svg>
);

export const SpeedIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M4 18a8 8 0 1 1 16 0" />
    <path d="M12 18l4-6" />
  </Svg>
);

export const LookIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <circle cx="12" cy="12" r="9" />
    <path d="M12 3a9 9 0 0 0 0 18z" fill="currentColor" stroke="none" />
  </Svg>
);

export const PersonIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <rect x="3" y="3" width="18" height="18" rx="3" strokeDasharray="3 3" />
    <circle cx="12" cy="10" r="3" />
    <path d="M6.5 21c.8-3.2 3-5 5.5-5s4.7 1.8 5.5 5" />
  </Svg>
);

export const MotionIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <rect x="7" y="7" width="10" height="10" rx="2" />
    <path d="M3 9V3h6M21 15v6h-6" />
  </Svg>
);

export const CropIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M6 2v14a2 2 0 0 0 2 2h14" />
    <path d="M18 22V8a2 2 0 0 0-2-2H2" />
  </Svg>
);

export const LayoutIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <rect x="2" y="4" width="20" height="16" rx="2" />
    <rect x="12" y="12" width="7" height="5" rx="1" />
  </Svg>
);

export const ChatIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M20 12a8 8 0 0 1-11.6 7.1L4 20l1-4.1A8 8 0 1 1 20 12z" />
    <path d="M9 11h.01M12 11h.01M15 11h.01" />
  </Svg>
);

export const StyleIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M15 4l5 5L9 20H4v-5z" />
    <path d="M13 6l5 5" />
    <path d="M4 4h.01M7 2h.01M2 7h.01" />
  </Svg>
);

// Ad maker
export const MegaphoneIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M3 11v2a1 1 0 0 0 1 1h3l6 4V6L7 10H4a1 1 0 0 0-1 1z" />
    <path d="M16.5 8.5a5 5 0 0 1 0 7" />
    <path d="M19 6a8.5 8.5 0 0 1 0 12" />
  </Svg>
);

// Make a video from an idea
export const BulbIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M9 18h6" />
    <path d="M10 21h4" />
    <path d="M12 3a6 6 0 0 0-3.5 10.9c.6.5 1 1.2 1 2V16h5v-.1c0-.8.4-1.5 1-2A6 6 0 0 0 12 3z" />
  </Svg>
);
export const ScreenIcon = (p: { size?: number }) => (
  <Svg size={p.size ?? 16}>
    <rect x="2" y="4" width="20" height="13" rx="2" />
    <path d="M8 21h8M12 17v4" />
    <circle cx="12" cy="10.5" r="2.5" />
  </Svg>
);
export const PageIcon = (p: { size?: number }) => (
  <Svg size={p.size ?? 16}>
    <path d="M6 2h9l5 5v15H6z" />
    <path d="M15 2v5h5M9 12h8M9 16h8" />
  </Svg>
);
export const ChartIcon = (p: { size?: number }) => (
  <Svg size={p.size ?? 16}>
    <path d="M4 20h16" />
    <path d="M7 16v-5M12 16V6M17 16v-8" />
  </Svg>
);
export const BoardIcon = (p: { size?: number }) => (
  <Svg size={p.size ?? 16}>
    <rect x="3" y="4" width="18" height="12" rx="1.5" />
    <path d="M8 20l4-4 4 4" />
    <path d="M7 12c2-3 3 1 5-2s3 1 5-1" />
  </Svg>
);

// 2026-12 layout: the jobs rail and the tools that left the More menu.
export const MediaIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <rect x="3" y="5" width="13" height="14" rx="2.5" />
    <path d="M16 10l5-3v10l-5-3" />
  </Svg>
);
export const MicIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <rect x="9" y="3" width="6" height="11" rx="3" />
    <path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21" />
  </Svg>
);
export const SpeakIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M4 5h11a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H9l-4 4v-4H4z" />
    <path d="M20 8.5a4 4 0 0 1 0 5" />
  </Svg>
);
export const WaveIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M3 12h2M7 8v8M11 5v14M15 9v6M19 7v10M21 12h0" />
  </Svg>
);
export const LipsIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M3 12c3-4 6-4 9-2 3-2 6-2 9 2-3 4-6 6-9 6s-6-2-9-6z" />
    <path d="M3 12h18" />
  </Svg>
);
export const FreezeIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M12 2v20M3.5 7l17 10M20.5 7l-17 10" />
    <path d="M9.5 3.5L12 6l2.5-2.5M9.5 20.5L12 18l2.5 2.5" />
  </Svg>
);
export const FlagIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M5 21V4M5 4h11l-2 4 2 4H5" />
  </Svg>
);
export const ImageIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <rect x="3" y="4" width="18" height="16" rx="3" />
    <circle cx="9" cy="10" r="2" />
    <path d="M21 16l-5-5-9 9" />
  </Svg>
);
export const NoteIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M6 3h9l4 4v14H6z" />
    <path d="M9 11h7M9 15h7M9 7h3" />
  </Svg>
);
export const ShieldIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z" />
    <path d="M8.5 12l2.5 2.5 4.5-5" />
  </Svg>
);
export const CubeIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M12 2.5l8.5 4.75v9.5L12 21.5l-8.5-4.75v-9.5z" />
    <path d="M3.5 7.25L12 12l8.5-4.75M12 12v9.5" />
  </Svg>
);
export const PublishIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M12 15V3M7 8l5-5 5 5" />
    <path d="M4 14v4a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3v-4" />
  </Svg>
);
export const EffectsIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <circle cx="6" cy="7" r="1.5" />
    <circle cx="16" cy="5" r="1" />
    <circle cx="18" cy="14" r="1.5" />
    <circle cx="8" cy="17" r="1" />
    <circle cx="12" cy="11" r="2" />
  </Svg>
);

/* Chat-first screens */
export const SendIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M12 19V5M6 11l6-6 6 6" />
  </Svg>
);
export const StopIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <rect x="7" y="7" width="10" height="10" rx="1.5" fill="currentColor" />
  </Svg>
);
export const MenuIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <rect x="3" y="4.5" width="18" height="15" rx="3" />
    <path d="M9 4.5v15" />
  </Svg>
);
export const NewChatIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M12 4H7a3 3 0 0 0-3 3v10a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3v-5" />
    <path d="M18.4 3.6a1.8 1.8 0 0 1 2.5 2.5L13 14l-3.4.9.9-3.4z" />
  </Svg>
);
export const GearIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M4 7h9M17 7h3M4 17h3M11 17h9" />
    <circle cx="15" cy="7" r="2" />
    <circle cx="9" cy="17" r="2" />
  </Svg>
);
export const ToolsIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <path d="M4 6h16M4 12h10M4 18h13" />
    <circle cx="17.5" cy="12" r="2" />
  </Svg>
);
export const CalendarIcon = (p: { size?: number }) => (
  <Svg size={p.size}>
    <rect x="4" y="5" width="16" height="15" rx="3" />
    <path d="M4 10h16M9 3v4M15 3v4" />
  </Svg>
);
