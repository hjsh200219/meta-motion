// 제목·자막 줄 나눔 검사 — node test_linebreak.mjs
import { strict as assert } from 'node:assert';
import { createRequire } from 'node:module';
import KoLineBreak from './data/linebreak.js';

const require = createRequire(import.meta.url);
assert.equal(require('./data/linebreak.js'), KoLineBreak);

const measure = (text) => [...text].length;
const wrap = (text, maxWidth, maxLines) => KoLineBreak.lines(text, { maxWidth, maxLines, measure });

const title = '2단계 · 파일 끌어 놓기';
assert.deepEqual(wrap(title, 11), { lines: ['2단계 ·', '파일 끌어 놓기'], fits: true });

const long = 'K-Data 연금계산기를 Claude 데스크톱 앱에 설치해 iM라이프·KDB생명·IBK연금보험 연금을 비교하는 법';
const longResult = {
  lines: [
    'K-Data 연금계산기를',
    'Claude 데스크톱 앱에 설치해',
    'iM라이프·KDB생명·IBK연금보험',
    '연금을 비교하는 법',
  ],
  fits: true,
};
assert.deepEqual(wrap(long, 22, 4), longResult);
assert.deepEqual(wrap(long, 26), longResult, '명사 덩어리와 짧은 마지막 구절을 보존한다');
assert.deepEqual(wrap(long, 26), longResult, '같은 입력은 같은 결과');
assert.equal(wrap(long, 26, 3).lines.length, 3, '명사 어절 뒤도 줄 수를 맞추려면 쓸 수 있다');

const particleWords = [
  '자료를', '문장을', '파일은', '화면이', '설치가', '앱에', '설정에서', 'PC로', '앱으로',
  '앱과', '도구와', '파일의', '설치도', '앱만', '여기까지', '지금부터', '기존보다',
];
const endingWords = ['설치해', '누르고', '보면서', '하며', '보면', '쉽게', '하지', '하니', '한다', '해요', '하죠', '하는', '끌어'];
for (const word of [...particleWords, ...endingWords]) {
  assert.deepEqual(wrap(`${word} 명사 시험 세부항목`, 10, 2).lines, [word, '명사 시험 세부항목'], word);
}
for (const noun of ['파일', 'Claude', '데스크톱', '123', '2단계']) {
  const tail = `${noun} 설치 안내`;
  assert.deepEqual(wrap(`안내를 ${tail}`, measure(tail), 2).lines, ['안내를', tail], noun);
}
assert.deepEqual(wrap('안내를 파일 끌어 놓기', 8, 2).lines, ['안내를', '파일 끌어 놓기']);
assert.deepEqual(wrap('2단계 · 파일을 끌어 놓기', 12, 2).lines, ['2단계 ·', '파일을 끌어 놓기']);

// 가운데 줄에서도 한 글자 낱말을 앞 어절과 붙인다.
for (const word of ['법', '것', '수', '앱']) {
  assert.deepEqual(wrap(`가나다라 보는 ${word} 뒤에 글 추가`, 11, 2).lines,
    [`가나다라 보는 ${word}`, '뒤에 글 추가'], word);
}
assert.deepEqual(wrap('웹 연결 대신 내 PC 설치', 9, 2).lines, ['웹 연결 대신', '내 PC 설치']);

// 가장 긴 줄이 더 길어져도 같은 줄 수라면 구분 기호 뒤를 택한다.
for (const mark of [' ·', ' —', ' –', ':', ',']) {
  assert.deepEqual(wrap(`안내${mark} 파일 끌어 놓기`, 9).lines, [`안내${mark}`, '파일 끌어 놓기']);
}
assert.deepEqual(wrap('접수→파일 끌어 놓기', 8).lines, ['접수→', '파일 끌어 놓기']);
assert.deepEqual(wrap('접수 → 파일 끌어 놓기', 8).lines, ['접수 →', '파일 끌어 놓기']);

// 구분 기호 뒤가 고아가 되면 앞의 일반 띄어쓰기를 고른다.
assert.deepEqual(wrap('제목 보기 설명, 법', 9).lines, ['제목 보기', '설명, 법']);
assert.deepEqual(wrap('가 나나, 법규', 6).lines, ['가 나나,', '법규'], '정확히 40%면 고아가 아니다');
assert.deepEqual(wrap('한국어 줄바꿈 법', 7).lines, ['한국어', '줄바꿈 법']);
assert.deepEqual(wrap('가나다라 마바사아', 4).lines, ['가나다라', '마바사아']);
assert.deepEqual(wrap('가나다라마 법', 5), { lines: ['가나다라마', '법'], fits: true });
assert.deepEqual(wrap('가나  다라\n마바 사아', 6).lines, ['가나 다라', '마바 사아']);

assert.deepEqual(wrap('iM라이프·KDB생명', 5), { lines: ['iM라이프·KDB생명'], fits: false });
assert.deepEqual(wrap('붙인\u00a0낱말', 3), { lines: ['붙인\u00a0낱말'], fits: false });
assert.deepEqual(wrap('가나다 라마', 5, 1), { lines: ['가나다 라마'], fits: false });
assert.deepEqual(wrap('가나다 라마 바사 아자', 4, 2), { lines: ['가나다 라마', '바사 아자'], fits: false });
assert.deepEqual(wrap('  ', 0), { lines: [], fits: true });

console.log('test_linebreak: ok');
