// 한 화면 글 예산 검사 — node test_text_budget.mjs
import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { runInNewContext } from 'node:vm';
import KoTextBudget from './data/text-budget.js';

const require = createRequire(import.meta.url);
assert.equal(require('./data/text-budget.js'), KoTextBudget);
const browser = { window: {} };
runInNewContext(readFileSync(new URL('./data/text-budget.js', import.meta.url), 'utf8'), browser);
assert.equal(browser.window.KoTextBudget.koChars('한글'), 2);

const { koChars, screenBudget, splitForBudget } = KoTextBudget;
assert.equal(koChars('한漢𠮷あカ'), 5);
assert.equal(koChars('Abé１２ 9!?·…「」'), 6.5);
assert.equal(koChars('한e\u0301か\u3099'), 2.5);
assert.equal(koChars('가\r\n나\n다'), 3);
assert.equal(koChars(''), 0);

const twelve = '가'.repeat(12);
assert.deepEqual(screenBudget({ texts: [twelve, twelve], seconds: 2 }),
  { chars: 24, limit: 24, ok: true, minSeconds: 2 });
assert.deepEqual(screenBudget({ texts: [twelve, twelve], seconds: 2, alsoReading: 4 }),
  { chars: 24, limit: 16, ok: false, minSeconds: 3 });
assert.deepEqual(screenBudget({ texts: ['가'.repeat(6), 'ab'], seconds: 1, cps: 9, alsoReading: 2 }),
  { chars: 7, limit: 7, ok: true, minSeconds: 1 });
assert.deepEqual(screenBudget({ texts: ['가'], seconds: 0.5 }),
  { chars: 1, limit: 6, ok: false, minSeconds: 0.8 });
assert.equal(screenBudget({ texts: ['가'], seconds: 0.8 }).ok, true);
assert.deepEqual(screenBudget({ texts: [], seconds: 0, alsoReading: 13 }),
  { chars: 0, limit: 0, ok: true, minSeconds: 0 });
assert.deepEqual(screenBudget({ texts: ['가'], seconds: 1, alsoReading: 12 }),
  { chars: 1, limit: 0, ok: false, minSeconds: Infinity });

const items = Object.freeze(['하나', '둘', '셋', '넷', '다섯']);
assert.deepEqual(splitForBudget(items, 4), { screens: [items.slice(0, 3), items.slice(3)], warnings: [] });
const tight = Object.freeze([twelve, '가'.repeat(8), 'ABC123', '다']);
assert.deepEqual(splitForBudget(tight, 2, { alsoReading: 4 }),
  { screens: [[twelve], tight.slice(1)], warnings: [] });
assert.deepEqual(splitForBudget([], 2), { screens: [], warnings: [] });

const long = '가'.repeat(33);
const threeLines = '첫째\n둘째\n셋째';
const mixed = Object.freeze(['처음', long, threeLines, '마지막']);
const proposal = splitForBudget(mixed, 2);
assert.deepEqual(proposal.screens, [['처음'], [long], [threeLines, '마지막']]);
assert.deepEqual(proposal.screens.flat(), mixed);
assert.deepEqual(proposal.warnings, [
  { index: 1, code: 'item_lines', chars: 33 },
  { index: 1, code: 'item_duration', chars: 33, minSeconds: 2.75 },
  { index: 2, code: 'item_lines', chars: 6 },
]);
assert.deepEqual(splitForBudget(mixed, 2), proposal);
assert.deepEqual(splitForBudget(['A'.repeat(64)], 4).warnings, []);

console.log('test_text_budget: ok');
