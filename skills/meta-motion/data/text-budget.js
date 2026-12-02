// 한 화면 글 예산: 브라우저 KoTextBudget, Node require 또는 기본 import.
(function (root, factory) {
  if (typeof module === 'object' && module.exports) module.exports = factory();
  else root.KoTextBudget = factory();
})(typeof window === 'undefined' ? globalThis : window, function () {
  'use strict';

  const HALF_CHAR = /[\p{Script=Latin}\p{N}\p{P}\p{White_Space}]/u;
  const ZERO_WIDTH = /[\r\n\p{M}\p{Cf}]/u;
  const LINE_BREAK = /\r\n?|\n/;
  const CHARS_PER_LINE = 16;
  const MAX_LINES = 2;
  const MAX_ITEMS = 3;
  const MIN_SECONDS = 0.8;

  function koChars(text) {
    let chars = 0;
    for (const char of text.normalize('NFC')) {
      if (!ZERO_WIDTH.test(char)) chars += HALF_CHAR.test(char) ? 0.5 : 1;
    }
    return chars;
  }

  function readingRate(seconds, cps, alsoReading) {
    for (const [name, value] of Object.entries({ seconds, cps, alsoReading })) {
      if (!Number.isFinite(value) || value < 0) throw new RangeError(`${name} must be finite and non-negative`);
    }
    return Math.max(0, cps - alsoReading);
  }

  function budget(chars, seconds, rate) {
    const minSeconds = chars === 0 ? 0 : Math.max(MIN_SECONDS, chars / rate);
    return { chars, limit: seconds * rate, ok: seconds >= minSeconds, minSeconds };
  }

  function screenBudget({ texts, seconds, cps = 12, alsoReading = 0 }) {
    const rate = readingRate(seconds, cps, alsoReading);
    const chars = texts.reduce((total, text) => total + koChars(text), 0);
    return budget(chars, seconds, rate);
  }

  function splitForBudget(items, seconds, { cps = 12, alsoReading = 0 } = {}) {
    const rate = readingRate(seconds, cps, alsoReading);
    const screens = [];
    const warnings = [];
    let screen = [];
    let screenChars = 0;

    for (const [index, item] of items.entries()) {
      const chars = koChars(item);
      const lines = item.split(LINE_BREAK);
      if (chars > CHARS_PER_LINE * MAX_LINES || lines.length > MAX_LINES ||
          (lines.length > 1 && lines.some(line => koChars(line) > CHARS_PER_LINE))) {
        warnings.push({ index, code: 'item_lines', chars });
      }
      if (screen.length && (screen.length === MAX_ITEMS || !budget(screenChars + chars, seconds, rate).ok)) {
        screens.push(screen);
        screen = [];
        screenChars = 0;
      }
      const { ok, minSeconds } = budget(chars, seconds, rate);
      if (!ok) {
        warnings.push({ index, code: 'item_duration', chars, minSeconds });
        screens.push([item]);
        continue;
      }
      screen.push(item);
      screenChars += chars;
    }
    if (screen.length) screens.push(screen);
    return { screens, warnings };
  }

  return { koChars, screenBudget, splitForBudget };
});
