/** The Qassa mark: a speech bubble whose two dots are the dots of ق, with
 *  a play button inside. Same drawing as brand/qassa-icon.svg. */
export function Mark({ size = 40 }: { size?: number }) {
  return (
    <svg className="mark" width={size} height={size} viewBox="0 0 1024 1024" aria-hidden="true">
      <defs>
        <linearGradient id="qassa-warm" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#FF9A5C" />
          <stop offset="1" stopColor="#F0502E" />
        </linearGradient>
      </defs>
      <rect width="1024" height="1024" rx="232" fill="url(#qassa-warm)" />
      <circle cx="436" cy="196" r="58" fill="#FFF8F2" />
      <circle cx="588" cy="196" r="58" fill="#FFF8F2" />
      <path d="M512 314a278 278 0 1 1-158 507l-104 52 34-116A278 278 0 0 1 512 314z" fill="#FFF8F2" />
      <path d="M452 474q0-34 30-18l168 92q28 16 0 32l-168 92q-30 16-30-18z" fill="url(#qassa-warm)" />
    </svg>
  );
}

/** Mark and name together: "Qassa" with "قصّة" beside it. */
export function Logo({ size = 44 }: { size?: number }) {
  return (
    <span className="logo" role="img" aria-label="Qassa قصّة" style={{ fontSize: size * 0.62 }}>
      <Mark size={size} />
      <span className="logo-latin" dir="ltr">Qassa</span>
      <span className="logo-arabic" dir="rtl" lang="ar">قصّة</span>
    </span>
  );
}
