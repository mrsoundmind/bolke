// Runs on Microsoft Teams and Zoom in the browser. Like meet.js: watches who
// is in the call and whose tile lights up while they talk, and hands that to
// the Bolke app every couple of seconds. It only reads the page: it never
// clicks, types, turns anything on or shows anything in the call, so nobody
// else in it can tell it's there.
//
// These pages change their markup now and then, so each platform lists a few
// ways to find tiles, names and the "talking" ring, and a tile with a
// coloured ring counts as talking whatever its classes say.

(() => {
  const POLL_MS = 250;
  const REPORT_MS = 2000;
  /** A pause shorter than this is the same stretch of talking. */
  const GAP_MS = 700;
  /** More tiles lit than this at once is a frame, not talking. */
  const MAX_TALKING = 3;

  const host = location.hostname;
  const platform = /zoom\.(us|com)$/.test(host) ? "zoom" : "teams";
  const SITES = {
    teams: {
      tiles: [
        '[data-tid="video-tile"]',
        '[data-cid="calling-participant-stream"]',
        "[data-stream-type]",
        '[data-tid^="participant-stream"]',
      ],
      names: [
        '[data-tid="participant-name"]',
        '[data-tid="display-name"]',
        '[data-cid="participant-name"]',
        '[class*="displayName"]',
      ],
      talking: [
        '[data-tid="voice-level-stream-outline"][class*="speaking"]',
        '[data-tid="voice-level-stream-outline"][data-is-speaking="true"]',
        '[data-is-speaking="true"]',
      ],
      roster: [
        '[data-tid^="participantsInCall-"] [data-tid*="name"]',
        '[data-cid="roster-participant"] [class*="name"]',
      ],
    },
    zoom: {
      tiles: [
        ".video-avatar__avatar",
        ".gallery-video-container__video-frame",
        ".speaker-active-container__video-frame",
        ".speaker-bar-container__video-frame",
      ],
      names: [
        ".video-avatar__avatar-name",
        ".video-avatar__avatar-footer span",
        '[class*="avatar-name"]',
      ],
      talking: [
        ".gallery-video-container__video-frame--active",
        ".speaker-active-container__video-frame",
      ],
      roster: [".participants-item__display-name"],
    },
  };
  const site = SITES[platform];
  const any = (list) => list.join(",");

  /** name -> { start, last } for someone talking now. */
  const open = new Map();
  /** Finished stretches not yet sent: { name, start, end }. */
  let done = [];
  const people = new Set();

  const clean = (text) =>
    (text || "")
      .replace(/\s+/g, " ")
      .replace(/\((you|You|me|Me|Host|host|Guest|guest)\)/g, "")
      .replace(/,?\s*(muted|unmuted|video on|video off|speaking)$/i, "")
      .trim();

  const usable = (name) =>
    !!name &&
    name.length >= 2 &&
    name.length <= 60 &&
    /\p{L}/u.test(name) &&
    !/^(you|me|mute|unmute|pin|more|more options)$/i.test(name);

  function nameOf(tile) {
    const el = tile.querySelector(any(site.names));
    let name = clean(el?.textContent);
    if (!usable(name)) name = clean(el?.getAttribute("title"));
    if (!usable(name)) name = clean(tile.getAttribute("aria-label"));
    return usable(name) ? name : null;
  }

  /** A visible coloured ring at least 2px wide. */
  function hasRing(el) {
    const st = getComputedStyle(el);
    const coloured = (c) => {
      const m = (c || "").match(/rgba?\(([^)]+)\)/);
      if (!m) return false;
      const [r, g, b, a = 1] = m[1].split(",").map((x) => parseFloat(x));
      if (a < 0.3) return false;
      return Math.max(r, g, b) - Math.min(r, g, b) > 40;
    };
    if (
      parseFloat(st.outlineWidth) >= 2 &&
      st.outlineStyle !== "none" &&
      coloured(st.outlineColor)
    )
      return true;
    if (
      parseFloat(st.borderTopWidth) >= 2 &&
      st.borderTopStyle !== "none" &&
      coloured(st.borderTopColor)
    )
      return true;
    const m = (st.boxShadow || "").match(
      /(rgba?\([^)]+\))\s+(-?[\d.]+)px\s+(-?[\d.]+)px\s+([\d.]+)px\s+([\d.]+)px/,
    );
    return !!m && parseFloat(m[5]) >= 2 && coloured(m[1]);
  }

  function talking(tile) {
    const hints = any(site.talking);
    if (tile.matches(hints) || tile.querySelector(hints)) return true;
    if (hasRing(tile)) return true;
    for (const f of tile.querySelectorAll(":scope > div, :scope > div > div"))
      if (hasRing(f)) return true;
    return false;
  }

  function heard(name, now) {
    const s = open.get(name);
    if (s && now - s.last <= GAP_MS) {
      s.last = now;
    } else {
      if (s) done.push({ name, start: s.start, end: s.last });
      open.set(name, { start: now, last: now });
    }
  }

  function poll() {
    const now = Date.now();
    const tiles = [...document.querySelectorAll(any(site.tiles))].filter(
      // A tile inside another tile is the same person.
      (t) => !t.parentElement?.closest(any(site.tiles)),
    );
    // Zoom's speaker view shows only the person talking, in the big frame.
    const lit = tiles.filter(talking);
    for (const tile of tiles) {
      const name = nameOf(tile);
      if (!name) continue;
      people.add(name);
      // Every tile "talking", or a crowd, means the hints matched the
      // layout, not talk.
      if (
        lit.includes(tile) &&
        lit.length <= MAX_TALKING &&
        (tiles.length < 2 || lit.length < tiles.length)
      )
        heard(name, now);
    }
    for (const el of document.querySelectorAll(any(site.roster))) {
      const name = clean(el.textContent);
      if (usable(name)) people.add(name);
    }
    for (const [name, s] of open) {
      if (now - s.last > GAP_MS) {
        done.push({ name, start: s.start, end: s.last });
        open.delete(name);
      }
    }
  }

  function report(final) {
    if (!people.size) return;
    if (final) {
      for (const [name, s] of open)
        done.push({ name, start: s.start, end: s.last });
      open.clear();
    }
    const speaking = done;
    done = [];
    try {
      chrome.runtime.sendMessage({
        type: "report",
        report: { platform, self: null, people: [...people], speaking },
        talkingNow: [...open.keys()],
      });
    } catch {
      // The add-on was reloaded; this page's copy is stale.
    }
  }

  setInterval(poll, POLL_MS);
  setInterval(() => report(false), REPORT_MS);
  window.addEventListener("pagehide", () => report(true));
})();
