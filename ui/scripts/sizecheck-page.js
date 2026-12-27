// The checks of `pnpm sizecheck` that run in the page (`sizecheck.ts` puts
// this file into it): what sticks out, is cut off, covers something else or
// is small for a finger. `sizecheck(options)` answers the findings
// (`RawFinding` in `sizecheck-lib.ts`, which judges them). It gets `reach`,
// `tells`, `tucked`, `crowds` and the numbers from there: `sizecheckReach`,
// `sizecheckTells`, `sizecheckTucked`, `sizecheckCrowds`, `sizecheckNumbers`.

/* global sizecheckReach, sizecheckTells, sizecheckTucked, sizecheckCrowds, sizecheckNumbers */

globalThis.sizecheck = ({ touch, view, large }) => {
  const root = document.documentElement;
  const { tolerance, touchGood } = sizecheckNumbers;
  const width = root.clientWidth;
  const height = root.clientHeight;
  window.scrollTo({ left: 0, top: 0, behavior: 'instant' });

  // --- Naming elements

  const ownName = (el) => {
    const id = el.id && !/\d/.test(el.id) ? `#${el.id}` : '';
    if (id !== '') return id;
    const classes = [...el.classList]
      .filter((name) => !name.startsWith('svelte-') && name !== 'menu-open')
      .slice(0, 2);
    return el.tagName.toLowerCase() + classes.map((name) => `.${name}`).join('');
  };
  /** The element with up to three around it: the same for elements alike,
   * such as the buttons of the rows of a table. */
  const selectorOf = (el) => {
    const names = [];
    for (let at = el; at && at !== document.body && names.length < 4; at = at.parentElement) {
      const name = ownName(at);
      names.unshift(name);
      if (name.startsWith('#')) break;
    }
    return names.join(' > ');
  };
  const textOf = (el) => {
    if (el === root) return '';
    const text =
      el.getAttribute('aria-label') || el.innerText || el.textContent || el.title || el.name || '';
    const line = text.replace(/\s+/g, ' ').trim();
    return line.length > 50 ? `${line.slice(0, 49)}…` : line;
  };
  const px = (value) => `${Math.round(value * 10) / 10}`;

  // --- What is there to see

  const seen = new Map();
  /** Whether nothing hides the element: not a closed menu, not text for
   * screen readers only. */
  const shown = (el) => {
    if (seen.has(el)) return seen.get(el);
    const style = getComputedStyle(el);
    // An element without a box of its own (`display: contents`) is as its
    // parent is; the browser would call it not visible.
    const boxless = style.display === 'contents';
    let is = boxless || el.checkVisibility({ opacityProperty: true, visibilityProperty: true });
    if (is && !boxless) {
      const { width: wide, height: high } = el.getBoundingClientRect();
      const { overflow, display, clipPath } = style;
      const page = el === root || el === document.body;
      is = !sizecheckTucked({ page, width: wide, height: high, overflow, display, clipPath });
    }
    if (is && el.parentElement) is = shown(el.parentElement);
    seen.set(el, is);
    return is;
  };
  const all = [...document.body.querySelectorAll('*')].filter(
    (el) => !el.closest('script, style, svg *, .notices') && shown(el),
  );
  const interactive = all.filter(
    (el) =>
      el.matches(
        'a[href], button, input, select, textarea, summary, [role="button"], [role="tab"], [role="switch"]',
      ) && getComputedStyle(el).pointerEvents !== 'none',
  );
  const boxOf = (el) => el.getBoundingClientRect();
  const has = (box) => box.width > 0 && box.height > 0;

  // --- Findings, elements alike together

  const found = new Map();
  const report = (check, el, value, detail, { smaller = false, partly = false } = {}) => {
    const selector = selectorOf(el);
    const key = `${check} ${selector}`;
    const before = found.get(key);
    if (before === undefined) {
      const text = textOf(el);
      found.set(key, { check, selector, text, count: 1, value, detail, partly });
      return;
    }
    before.count += 1;
    if (!partly) before.partly = false;
    if (smaller ? value < before.value : value > before.value) {
      before.value = value;
      before.detail = detail;
      before.text = textOf(el);
    }
  };

  // --- What the elements around an element hide or scroll

  const kind = (overflow) =>
    overflow === 'visible' ? 'visible' : /auto|scroll/.test(overflow) ? 'scroll' : 'hidden';
  const pageKind = (axis) => {
    const styles = [getComputedStyle(root), getComputedStyle(document.body)];
    return styles.some((style) => kind(style[axis]) === 'hidden') ? 'hidden' : 'scroll';
  };
  const page = { width, height, x: pageKind('overflowX'), y: pageKind('overflowY') };

  /** The elements around `el` that clip it, from the inside out, and
   * whether it stands fixed in the window. */
  const around = (el, itself) => {
    const clips = [];
    let position = itself ? 'static' : getComputedStyle(el).position;
    let ellipsis = false;
    let fixed = position === 'fixed';
    for (let at = itself ? el : el.parentElement; at && !fixed; at = at.parentElement) {
      if (at === document.body || at === root) break;
      const style = getComputedStyle(at);
      // An element placed absolutely ignores those around it up to the
      // one it is placed in.
      const holds =
        position !== 'absolute' || style.position !== 'static' || style.transform !== 'none';
      if (holds) {
        const x = kind(style.overflowX);
        const y = kind(style.overflowY);
        if (style.textOverflow === 'ellipsis' || style.webkitLineClamp !== 'none') ellipsis = true;
        if (style.display !== 'inline' && (x !== 'visible' || y !== 'visible')) {
          const { left, top, right, bottom } = boxOf(at);
          clips.push({ left, top, right, bottom, x, y });
        }
        position = style.position;
        fixed = position === 'fixed';
      }
    }
    return { clips, ellipsis, fixed };
  };

  /** What of `box`, `el`'s own or its text's, can never be seen. */
  const checkReach = (el, box, isText) => {
    const { clips, ellipsis, fixed } = around(el, isText);
    const window = fixed ? { ...page, x: 'hidden', y: 'hidden' } : page;
    const { cutX, cutY, outX, outY } = sizecheckReach(box, clips, window);
    // The box of a line of text is higher than its letters.
    const slack = isText ? Math.max(tolerance, box.height * 0.2) : tolerance;
    if (outX > tolerance || outY > slack) {
      const parts = [];
      if (outX > tolerance) parts.push(`${px(outX)} px beside the window`);
      if (outY > slack) parts.push(`${px(outY)} px above or below the window`);
      report('unreachable', el, Math.max(outX, outY), parts.join(', '));
    } else if (isText && (cutX >= box.width || cutY >= box.height)) {
      // Not to be seen at all: a list that shows as many as fit.
    } else if (!ellipsis && (cutX > tolerance || cutY > slack)) {
      const parts = [];
      if (cutX > tolerance) parts.push(`${px(cutX)} of ${px(box.width)} px of its width cut off`);
      if (cutY > slack) parts.push(`${px(cutY)} of ${px(box.height)} px of its height cut off`);
      report('clipped', el, Math.max(cutX, cutY), parts.join(', '));
    }
  };

  // Where everything is scrolled to, as some checks scroll.
  const positions = new Map(
    [root, ...all]
      .filter((el) => el.scrollHeight > el.clientHeight || el.scrollWidth > el.clientWidth)
      .map((el) => [el, [el.scrollLeft, el.scrollTop]]),
  );
  const scrollBack = () => {
    for (const [el, [left, top]] of positions) {
      if (el.scrollLeft !== left || el.scrollTop !== top) {
        el.scrollTo({ left, top, behavior: 'instant' });
      }
    }
  };

  // 1. The page scrolls sideways.
  const over = root.scrollWidth - width;
  if (over > 0) {
    const sticksOut = (el) => {
      const box = boxOf(el);
      if (!has(box) || box.right <= width + 1) return false;
      const { clips, fixed } = around(el, false);
      return !fixed && clips.every((clip) => clip.x === 'visible' || clip.right > width + 1);
    };
    const out = new Set(all.filter(sticksOut));
    // The outermost of them: what is in it sticks out with it.
    const outermost = [...out].filter((el) => !out.has(el.parentElement));
    for (const el of outermost) {
      const box = boxOf(el);
      report(
        'sideways',
        el,
        box.right - width,
        `the page is ${root.scrollWidth} px wide in a window of ${width}; ` +
          `this is ${px(box.width)} px wide and ends at ${px(box.right)}`,
      );
    }
    if (outermost.length === 0) {
      report('sideways', root, over, `the page is ${root.scrollWidth} px wide, not ${width}`);
    }
  }

  // 2. Out of reach, or cut off: text by the box of its lines, and what
  // can be operated and pictures by their own.
  for (const el of all) {
    const texts = [...el.childNodes].filter(
      (node) => node.nodeType === Node.TEXT_NODE && node.data.trim() !== '',
    );
    // A select or a text field shows its text its own way.
    if (texts.length > 0 && !el.matches('select, option, optgroup, textarea')) {
      const range = document.createRange();
      range.setStartBefore(texts[0]);
      range.setEndAfter(texts.at(-1));
      const box = range.getBoundingClientRect();
      if (has(box)) checkReach(el, box, true);
    } else if (interactive.includes(el) || el.matches('img, canvas')) {
      const box = boxOf(el);
      if (has(box)) checkReach(el, box, false);
    }
  }

  // 2a. On a large screen a table may scroll sideways, but not with its
  // buttons out of sight: nobody looks for them there.
  if (large) {
    for (const el of interactive) {
      if (!el.matches('button, a.button, input, select') || el.closest('thead')) continue;
      const box = boxOf(el);
      if (!has(box)) continue;
      const { clips } = around(el, false);
      const beyond = Math.max(
        0,
        ...clips.filter((clip) => clip.x === 'scroll').map((clip) => box.right - clip.right),
      );
      if (beyond > tolerance) {
        const share = Math.min(beyond, box.width);
        report(
          'hidden',
          el,
          beyond,
          `${px(share)} of ${px(box.width)} px of its width only seen by scrolling sideways`,
        );
      }
    }
  }

  // 2b. Something is wider than the panel, field or card it is in.
  const drawn = (el) => {
    const style = getComputedStyle(el);
    if (style.display === 'contents') return false;
    return !/, 0\)$|^transparent$/.test(style.backgroundColor) || style.borderRightWidth !== '0px';
  };
  const poking = new Set();
  for (const el of all) {
    if (['absolute', 'fixed'].includes(getComputedStyle(el).position)) continue;
    // What is in something reported sticks out with it.
    if (poking.has(el.parentElement)) {
      poking.add(el);
      continue;
    }
    if (getComputedStyle(el).display === 'inline') continue;
    let panel = el.parentElement;
    while (panel && panel !== document.body && !drawn(panel)) {
      if (getComputedStyle(panel).overflowX !== 'visible') panel = null;
      else panel = panel.parentElement;
    }
    if (!panel || panel === document.body || panel === root) continue;
    if (getComputedStyle(panel).overflowX !== 'visible' || panel.matches('td, th, tr')) continue;
    const box = boxOf(el);
    const outer = boxOf(panel);
    const more = Math.max(box.right - outer.right, outer.left - box.left);
    if (!has(box) || more <= tolerance) continue;
    poking.add(el);
    // Reported already, by what is worse about it.
    const known = ['sideways', 'unreachable'].some((check) =>
      found.has(`${check} ${selectorOf(el)}`),
    );
    if (known) continue;
    report('poking', el, more, `${px(more)} px beyond \`${selectorOf(panel)}\``);
  }

  /** Whether `el` or something around it up to `panel` hides what sticks
   * out at its side. */
  const cutBeside = (el, panel) => {
    for (let at = el; at; at = at.parentElement) {
      if (getComputedStyle(at).overflowX !== 'visible') return true;
      if (at === panel) return false;
    }
    return false;
  };

  // 2c. In a race view text sticks out of its panel, row or card, also where
  // the element it is in does not: a page's grow with what is in them, a
  // view's have their place.
  if (view) {
    for (const el of all) {
      const text = [...el.childNodes].find(
        (node) => node.nodeType === Node.TEXT_NODE && sizecheckTells(node.data),
      );
      if (text === undefined || drawn(el)) continue;
      let panel = el.parentElement;
      let placed = getComputedStyle(el).position !== 'static';
      while (panel && panel !== document.body && !drawn(panel) && !placed) {
        placed = getComputedStyle(panel).position === 'absolute';
        panel = panel.parentElement;
      }
      if (!panel || panel === document.body || placed) continue;
      const range = document.createRange();
      range.selectNodeContents(text);
      const box = range.getBoundingClientRect();
      const outer = boxOf(panel);
      if (!has(box)) continue;
      const beside = Math.max(box.right - outer.right, outer.left - box.left);
      if (beside > tolerance && !poking.has(el) && !cutBeside(el, panel)) {
        report('poking', el, beside, `${px(beside)} px beyond \`${selectorOf(panel)}\``);
      }
      const more = Math.max(box.bottom - outer.bottom, outer.top - box.top);
      // The box of a line of text is higher than its letters.
      if (more <= Math.max(tolerance, box.height * 0.2)) continue;
      report('poking', el, more, `${px(more)} px above or below \`${selectorOf(panel)}\``);
    }
  }

  // Bars that stay in place while the page scrolls: how much of the window
  // they leave.
  const layers = '.backdrop, dialog, [role="dialog"], .arm-screen, .menu, .lost-warning';
  if (!view) {
    for (const el of all) {
      if (!['sticky', 'fixed'].includes(getComputedStyle(el).position) || el.closest(layers))
        continue;
      const box = boxOf(el);
      const share = sizecheckCrowds(box, { width, height }, root.scrollHeight);
      if (share !== null) {
        report('crowding', el, share, `${px(box.height)} px high, ${share} % of the window`);
      }
    }
  }

  /** Scrolls `el` to where nothing that stays in place lies over it, if
   * there is such a place: the middle of the window, its end or start. */
  const bringUp = (el) => {
    for (const block of ['center', 'end', 'start', 'center']) {
      el.scrollIntoView({ block, inline: 'center', behavior: 'instant' });
      const { left, top, width: wide, height: high } = boxOf(el);
      const hit = document.elementFromPoint(left + wide / 2, top + high / 2);
      if (hit !== null && (hit === el || el.contains(hit) || hit.contains(el))) return;
    }
  };

  // 4. Small for a finger.
  if (touch) {
    /** What a touch may hit for `el`: a field's label too, and a whole
     * row of a table that opens on a touch. */
    const targetOf = (el) => {
      const boxes = [boxOf(el)];
      for (const label of el.labels ?? []) if (shown(label)) boxes.push(boxOf(label));
      const row = el.matches('a') ? el.closest('tr') : null;
      if (row && getComputedStyle(row).cursor === 'pointer') boxes.push(boxOf(row));
      return {
        width: Math.max(...boxes.map((box) => box.width)),
        height: Math.max(...boxes.map((box) => box.height)),
      };
    };
    const inText = (el) =>
      el.matches('a') &&
      getComputedStyle(el).display === 'inline' &&
      [...el.parentElement.childNodes].some(
        (node) => node.nodeType === Node.TEXT_NODE && node.data.trim().length > 1,
      );
    /** How far around its middle a touch hits `el`, across and down: more
     * than its box if it has a larger area for fingers around it. */
    const areaOf = (el) => {
      bringUp(el);
      const { left, top, width: wide, height: high } = boxOf(el);
      const x = left + wide / 2;
      const y = top + high / 2;
      const layer = document.elementFromPoint(x, y)?.closest(layers);
      if (layer && !layer.contains(el)) return null;
      const hits = (dx, dy) => {
        const hit = document.elementFromPoint(x + dx, y + dy);
        return hit !== null && (hit === el || el.contains(hit));
      };
      let half = false;
      const reachOf = (across, down) => {
        let far = 0;
        while (far < touchGood / 2 && hits(across * (far + 1), down * (far + 1))) far += 1;
        const beyond = document.elementFromPoint(x + across * (far + 1), y + down * (far + 1));
        const over = beyond?.closest(layers);
        if (over && !over.contains(el)) half = true;
        return far;
      };
      const area = {
        width: Math.max(wide, reachOf(-1, 0) + reachOf(1, 0)),
        height: Math.max(high, reachOf(0, -1) + reachOf(0, 1)),
      };
      // Partly behind an open menu: no measure of it.
      return half ? null : area;
    };
    for (const el of interactive) {
      if (inText(el) || !has(boxOf(el))) continue;
      let box = targetOf(el);
      if (Math.min(box.width, box.height) < touchGood - 0.5 && el.matches('button, a, summary')) {
        const area = areaOf(el);
        // Behind an open menu or question: nobody touches it now.
        if (area === null) continue;
        box = {
          width: Math.max(box.width, area.width),
          height: Math.max(box.height, area.height),
        };
      }
      const side = Math.min(box.width, box.height);
      // Half a pixel less is rounding.
      if (side < touchGood - 0.5) {
        report('touch', el, side, `${px(box.width)}×${px(box.height)} px`, { smaller: true });
      }
    }
  }

  scrollBack();

  // 5. A race view is to fit the window.
  if (view) {
    const more = root.scrollHeight - height;
    if (more > 1) {
      report('scrolling', root, more, `${root.scrollHeight} px high in a window of ${height}`);
    }
    for (const el of all) {
      if (kind(getComputedStyle(el).overflowY) !== 'scroll') continue;
      const inside = el.scrollHeight - el.clientHeight;
      if (inside > 1) {
        report('scrolling', el, inside, `${el.scrollHeight} px high in ${el.clientHeight}`);
      }
    }
  }

  // 3a. In a race view, text under what stays in place over it: lamps,
  // buttons. The start lights of a countdown cover the view on purpose.
  if (view) {
    // Also what lets a touch through covers what is below.
    const style = document.createElement('style');
    style.textContent = '* { pointer-events: auto !important; }';
    document.head.append(style);
    /** What stays in place, shows and lies over `el` at this point. */
    const over = (el, x, y) => {
      for (const hit of document.elementsFromPoint(x, y)) {
        if (hit === el || el.contains(hit) || hit.contains(el)) return null;
        if (!shown(hit.closest('svg') ?? hit)) continue;
        // The rain and the confetti are drawn on a clear sheet over it all.
        if (hit.matches('canvas') && boxOf(hit).width >= width) continue;
        if (hit.closest(`${layers}, .start-lights.big, .notices`)) return null;
        for (let at = hit; at && !at.contains(el); at = at.parentElement) {
          if (getComputedStyle(at).position === 'fixed') return at;
        }
      }
      return null;
    };
    for (const el of all) {
      // An empty area may be covered, and so may a dash for no value.
      const text = [...el.childNodes].find(
        (node) => node.nodeType === Node.TEXT_NODE && sizecheckTells(node.data),
      );
      if (text === undefined) continue;
      const range = document.createRange();
      range.selectNodeContents(text);
      const box = range.getBoundingClientRect();
      if (!has(box)) continue;
      const points = [0.02, 0.15, 0.3, 0.5, 0.7, 0.85, 0.98];
      const hits = points
        .map((across) => over(el, box.left + box.width * across, box.top + box.height / 2))
        .filter((hit) => hit !== null);
      if (hits.length === 0) continue;
      const share = Math.round((100 * hits.length) / points.length);
      report('overlaid', el, share, `${share} % of it under \`${selectorOf(hits[0])}\``);
    }
    style.remove();
  }

  // 3b. Covered by something else: what lies on top at nine points of each
  // element that can be operated, scrolled to where it is free if it can be.
  /** What stands on top of `el` at this point; `null`: nothing else. */
  const onTop = (el, x, y) => {
    if (x < 0 || y < 0 || x >= width || y >= height) return null;
    const hit = document.elementFromPoint(x, y);
    if (hit === null || hit === el || el.contains(hit) || hit.contains(el)) return null;
    const labels = [...(el.labels ?? [])];
    if (labels.some((label) => label.contains(hit))) return null;
    // An open menu or question covers the page on purpose.
    const layer = hit.closest(layers);
    if (layer !== null && !layer.contains(el)) return null;
    return hit;
  };
  for (const el of interactive) {
    bringUp(el);
    // A link over several lines: its first line.
    const box = el.getClientRects()[0];
    if (box === undefined || !has(box)) continue;
    // Not cut off by a list that scrolls around it.
    const { clips } = around(el, false);
    const inClips = (x, y) =>
      clips.every((clip) => x >= clip.left && x <= clip.right && y >= clip.top && y <= clip.bottom);
    let covered = 0;
    let points = 0;
    let middle = null;
    let by = null;
    for (const across of [0.1, 0.5, 0.9]) {
      for (const down of [0.15, 0.5, 0.85]) {
        const x = box.left + box.width * across;
        const y = box.top + box.height * down;
        if (!inClips(x, y)) continue;
        points += 1;
        const hit = onTop(el, x, y);
        if (hit === null) continue;
        covered += 1;
        by ??= hit;
        if (across === 0.5 && down === 0.5) middle = hit;
      }
    }
    if (covered > 0) {
      const top = middle ?? by;
      const share = Math.round((100 * covered) / points);
      report(
        'covered',
        el,
        share,
        `${share} % of its points under \`${selectorOf(top)}\` “${textOf(top)}”`,
        { partly: middle === null },
      );
    }
  }
  scrollBack();
  return [...found.values()];
};
