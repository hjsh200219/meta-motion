// 제목·자막 줄 나눔: 브라우저 KoLineBreak, Node require 또는 기본 import.
(function (root, factory) {
  if (typeof module === 'object' && module.exports) module.exports = factory();
  else root.KoLineBreak = factory();
})(typeof window === 'undefined' ? globalThis : window, function () {
  'use strict';

  const particles = ['를', '을', '는', '은', '이', '가', '에', '에서', '로', '으로', '와', '과', '의', '도', '만', '까지', '부터', '보다'];
  const endings = ['해', '고', '며', '서', '면', '게', '지', '니', '다', '요', '죠', '어'];
  const suffixes = [...particles, ...endings];
  const dependent = /^(?:[가-힣]|때문|대로|만큼|나위)$/;
  // 한 글자라도 관형사는 뒤의 어절과 붙인다. 예: 내 PC, 세 가지.
  const determiners = new Set(['내', '네', '제', '새', '헌', '첫', '맨', '온', '한', '두', '세', '몇', '각', '매', '이', '그', '저']);
  const applied = new WeakMap();

  function breakCost(text, to, word) {
    if (/(?: [·—–]|[:,→])$/.test(text.slice(Math.max(0, to - 2), to))) return 0;
    return suffixes.some(suffix => word.length > suffix.length && word.endsWith(suffix)) ? 1 : 5;
  }

  function canvasMeasure(el) {
    const doc = el.ownerDocument;
    const style = doc.defaultView.getComputedStyle(el);
    const ctx = doc.createElement('canvas').getContext('2d');
    ctx.font = `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
    ctx.letterSpacing = style.letterSpacing === 'normal' ? '0px' : style.letterSpacing;
    ctx.wordSpacing = style.wordSpacing === 'normal' ? '0px' : style.wordSpacing;
    ctx.fontKerning = style.fontKerning;
    return (text) => ctx.measureText(text).width;
  }

  function lines(text, { maxWidth, measure, maxLines = Infinity, element } = {}) {
    if (!(maxWidth >= 0)) throw new RangeError('maxWidth must be non-negative');
    if (maxLines !== Infinity && (!Number.isInteger(maxLines) || maxLines < 1)) {
      throw new RangeError('maxLines must be a positive integer');
    }
    // HTML의 일반 공백만 접는다. 줄 바꿈을 막는 NBSP는 낱말 안에 남긴다.
    text = text.replace(/[\t\n\f\r ]+/g, ' ').replace(/^ | $/g, '');
    if (!text) return { lines: [], fits: true };
    if (!measure) {
      const sample = element || (typeof document !== 'undefined' && document.body);
      if (!sample) throw new TypeError('measure is required without a browser element');
      measure = canvasMeasure(sample);
    }
    if (measure(text) <= maxWidth) return { lines: [text], fits: true };

    // 끝 인덱스와 다음 줄 시작 인덱스를 따로 기록해 붙어 있는 화살표도 보존한다.
    const breaks = [{ from: 0 }];
    for (const match of text.matchAll(/→ ?| /g)) {
      const from = match.index + match[0].length;
      const rest = text.slice(from);
      if (!rest || /^(?:[·—–:,](?: |$)|→)/.test(rest)) continue;
      const to = match.index + Number(match[0].startsWith('→'));
      const previous = text.slice(Math.max(text.lastIndexOf(' ', to - 1), text.lastIndexOf('→', to - 1)) + 1, to);
      const following = rest.split(/[ →]/, 1)[0].replace(/[.,:!?…]+$/, '');
      const detachesWord = determiners.has(previous) || (dependent.test(following) && !determiners.has(following));
      breaks.push({ from, to, cost: breakCost(text, to, previous), detachesWord });
    }
    const end = breaks.length;
    breaks.push({ to: text.length });
    const part = (start, stop) => text.slice(breaks[start].from, breaks[stop].to);
    const widths = Array.from(breaks, () => []);
    const width = (start, stop) => widths[start][stop] ??= measure(part(start, stop));
    const singleWord = breaks.slice(0, end).map(({ from }) => !/[ →]/.test(text.slice(from)));
    const limit = maxLines < end ? maxLines : Infinity;

    function solve(widthLimit, minimizeOverflow = false) {
      const memo = new Map();
      function best(start, remaining, orphanIfLast) {
        const key = `${start}:${remaining}:${orphanIfLast}`;
        if (memo.has(key)) return memo.get(key);
        let winner = null;
        for (let stop = remaining === 1 ? end : start + 1; stop <= end; stop++) {
          const currentWidth = width(start, stop);
          if (currentWidth > widthLimit) continue;
          let next = null;
          if (stop < end) {
            // 한 어절 고아에 더해, 바로 앞 줄의 ⅓도 안 되는 마지막 구절을 피한다.
            const lastRatio = singleWord[stop] ? 0.4 : 1 / 3;
            const lastIsShort = width(stop, end) < currentWidth * lastRatio;
            next = best(stop, remaining - 1, lastIsShort);
            if (!next) continue;
          }
          const shortfall = widthLimit ? Math.max(0, 0.5 - currentWidth / widthLimit) : 0;
          const candidate = {
            stop, next,
            orphan: next ? next.orphan : Number(orphanIfLast),
            detached: (next?.detached ?? 0) + Number(next !== null && breaks[stop].detachesWord),
            cost: (next?.cost ?? 0) + (next ? 2 + breaks[stop].cost : 0) + 8 * shortfall ** 2,
            widest: Math.max(currentWidth, next?.widest ?? 0),
          };
          // 고아와 떨어진 한 글자 낱말을 먼저 피한다. 줄을 하나 늘리는 비용은 명사 뒤를 끊는 비용보다 작다.
          const order = winner && (minimizeOverflow ? candidate.widest - winner.widest :
            candidate.orphan - winner.orphan || candidate.detached - winner.detached ||
            candidate.cost - winner.cost || candidate.widest - winner.widest);
          if (!winner || order < 0) winner = candidate;
        }
        memo.set(key, winner);
        return winner;
      }
      return best(0, limit, false);
    }

    let layout = solve(maxWidth);
    const fits = layout !== null;
    // 폭을 넘길 수밖에 없으면 가장 작은 폭 초과를 구하고 같은 우선순위로 다시 고른다.
    if (!fits) layout = solve(solve(Infinity, true).widest);
    const result = [];
    for (let start = 0; layout; layout = layout.next) {
      result.push(part(start, layout.stop));
      start = layout.stop;
    }
    return { lines: result, fits };
  }

  function apply(el, opts = {}) {
    const previous = applied.get(el);
    const repeated = previous && previous.html === el.innerHTML;
    if (!repeated && el.childElementCount) {
      throw new TypeError('KoLineBreak.apply expects a plain-text element');
    }
    const source = repeated ? previous.source : el.textContent;
    const doc = el.ownerDocument;
    let { maxWidth } = opts;
    if (maxWidth === undefined) {
      const style = doc.defaultView.getComputedStyle(el);
      maxWidth = Math.max(0, el.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight));
    }
    const result = lines(source, { ...opts, element: el, maxWidth });
    const fragment = doc.createDocumentFragment();
    for (const line of result.lines) {
      if (fragment.lastChild) fragment.append(doc.createElement('br'));
      const span = doc.createElement('span');
      span.style.whiteSpace = 'nowrap';
      span.textContent = line;
      fragment.append(span);
    }
    el.replaceChildren(fragment);
    applied.set(el, { source, html: el.innerHTML });
    return result;
  }

  return { lines, apply };
});
