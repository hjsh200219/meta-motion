"""check.py 검사 — python3 test_check.py (네트워크·브라우저 없음 · 안전 영역 실제 실행은 SKILL.md 의 check 명령으로 따로 확인)."""
import json, os, subprocess, sys, tempfile
from pathlib import Path
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import check

with tempfile.TemporaryDirectory() as td:
    p = Path(td)
    (p / 'compositions').mkdir()
    (p / 'js').mkdir()
    (p / 'node_modules' / 'x').mkdir(parents=True)
    # 컴포지션 HTML: lint 가 이미 잡는 Math.random 은 다시 알리지 않고, lint 가 놓치는 것만 알린다
    (p / 'index.html').write_text('<script>\nconst a = Math.random();\nsetTimeout(() => go(), 50);\n'
                                  'tl.to("#t", { scrambleText: { text: "A" } }, 1);\n</script>', encoding='utf-8')
    (p / 'compositions' / 's2.html').write_text('<script>\ngsap.ticker.add(tick);\n// setInterval 은 주석이라 무시\n'
                                                 'gsap.delayedCall(1, f);\n</script>', encoding='utf-8')
    # 외부 JS 는 lint 가 아예 보지 않는다 — 전부 알린다
    (p / 'js' / 'scene.js').write_text('const r = Math.random();\nconst n = Date.now();\nrequestAnimationFrame(f);\n'
                                       'const ok = rand(seed); // Math.random 대신 시드\n', encoding='utf-8')
    # 남의 라이브러리·묶음 파일은 보지 않는다
    (p / 'js' / 'gsap.min.js').write_text('Math.random();setTimeout(f)', encoding='utf-8')
    (p / 'node_modules' / 'x' / 'i.js').write_text('Math.random()', encoding='utf-8')

    got = [(f['file'], f['line'], f['code']) for f in check.scan(p)]
    assert got == [
        ('compositions/s2.html', 2, 'gsap_ticker'),
        ('compositions/s2.html', 4, 'gsap_delayed_call'),
        ('index.html', 3, 'timer'),
        ('index.html', 4, 'scramble_text'),
        ('js/scene.js', 1, 'math_random'),
        ('js/scene.js', 2, 'date_now'),
        ('js/scene.js', 3, 'raf'),
    ], got
    # 한 줄이 1000자를 넘는 JS(압축 묶음)와 .min/.iife/.bundle/.umd 이름은 남의 라이브러리로 보고 건너뛴다 — 건너뛴 파일은 따로 알린다
    (p / 'js' / 'shaders.iife.js').write_text('Math.random()', encoding='utf-8')
    (p / 'js' / 'packed.js').write_text('Math.random();' + 'x' * 1200, encoding='utf-8')
    assert [r for _, r in check.files(p)] == ['compositions/s2.html', 'index.html', 'js/scene.js'], list(check.files(p))
    assert check.skipped(p) == ['js/packed.js'], check.skipped(p)  # 이름이 .min/.iife 인 것은 라이브러리가 분명해 알리지 않는다
    sev = {f['code']: f['severity'] for f in check.scan(p)}
    assert sev['timer'] == 'warning' and sev['math_random'] == 'error' and sev['gsap_delayed_call'] == 'warning', sev

# 렌더 전 CLI에서 제목·자막의 명시 줄 나눔 흔적을 확인한다.
with tempfile.TemporaryDirectory() as td:
    p = Path(td)
    (p / 'index.html').write_text('''<style>.fixed-line { white-space: nowrap }</style>
<h1 class="title" style="word-break:keep-all">2단계 · 파일 끌어 놓기</h1>
<p class="caption">받은 <b>파일을</b> 이 창 위로 끌어다 놓기</p>
<p class="caption"><span class="fixed-line">파일을 받아</span><br><span style="white-space:nowrap">여기에 놓기</span></p>
<h2 style="white-space: nowrap">폭이 넉넉한 한 줄</h2>
<p class="sub">한줄</p>
<p>일반 본문은 검사 대상 밖</p>
<!-- <h1>주석 속 제목</h1> -->
<script>const html = '<h1>문자열 속 제목</h1>';</script>''', encoding='utf-8')
    (p / 'scene.html').write_text('''<script src="assets/linebreak.js?v=1"></script>
<h2 class="title">공용 도구로 적용할 제목</h2>''', encoding='utf-8')
    (p / 'inline.html').write_text('''<h2 class="title">공용 도구를 부르는 제목</h2>
<script>KoLineBreak.apply(document.querySelector('.title'));</script>''', encoding='utf-8')
    cmd = [sys.executable, str(Path(__file__).with_name('motion.py')), 'check', td, '--no-zone', '--json']
    result = subprocess.run(cmd, capture_output=True, text=True, check=True)
    findings = json.loads(result.stdout)['linebreak']
    assert [(f['file'], f['line'], f['severity']) for f in findings] == [
        ('index.html', 2, 'warning'), ('index.html', 3, 'warning'),
    ], findings
    assert subprocess.run([*cmd, '--strict'], capture_output=True).returncode == 1

# 정적 글 예산은 줄 나눔 도구 사용 여부와 별개로 본다.
with tempfile.TemporaryDirectory() as td:
    p = Path(td)
    (p / 'index.html').write_text('\n'.join([
        '<script src="assets/linebreak.js"></script>',
        f'<h1>{"가" * 32}!</h1>',
        '<div class="body-copy">첫째<br/>둘째<br>셋째</div>',
        f'<p>{"가" * 16}<br>{"가" * 16}</p>',
        f'<div class="caption">{"A" * 60}&nbsp;１2!</div>',
        f'<p>{"가" * 32}<b>漢</b></p>',
        f'<div class="caption">{"𠮷" * 32}&hellip;</div>',
        f'<p>앞<script>const text = "{"가" * 40}";</script>뒤</p>',
        f'<div>{"가" * 40}</div>',
        f'<div class="caption"><span style="white-space: nowrap">{"가" * 17}</span></div>',
        '<div class="caption-track">',
        f'  <div class="caption" data-start="0">{"가" * 20}</div>',
        f'  <div class="caption" data-start="2">{"나" * 20}</div>',
        f'  <div class="caption" data-start="4">{"다" * 33}</div>',
        '</div>',
    ]), encoding='utf-8')
    cmd = [sys.executable, str(Path(__file__).with_name('motion.py')), 'check', td, '--no-zone', '--json']
    result = subprocess.run(cmd, capture_output=True, text=True, check=True)
    findings = json.loads(result.stdout)['text_budget']
    assert [(f['file'], f['line'], f['severity']) for f in findings] == [
        ('index.html', n, 'warning') for n in (2, 3, 6, 7, 10, 14)
    ], findings
    assert '32.5' in findings[0]['message'] and '3줄' in findings[1]['message'], findings
    assert '16' in findings[4]['message'], findings
    strict = subprocess.run([*cmd, '--strict'], capture_output=True, text=True)
    assert strict.returncode == 1 and json.loads(strict.stdout)['linebreak'] == [], strict.stdout

# 안전 영역 띠(2026-11-11 기준): 위·아래는 경고 두께(위 240·아래 480)로 한 번 돌리고 글자 깊이로 오류(위 120·아래 320)를 가른다
# 오른쪽은 좋아요·댓글 버튼 열 — 폭 120px, 세로 화면 45%~83% 만
z = check.zones(1080, 1920, seek='0.2,0.7')
assert [n for n, _ in z] == ['top', 'bottom', 'right'], z
assert z[0][1] == 'x0=0;y0=0;x1=1;y1=0.125;severity=warning;seek=0.2,0.7', z[0]
assert z[1][1] == 'x0=0;y0=0.75;x1=1;y1=1;severity=warning;seek=0.2,0.7', z[1]
assert z[2][1] == 'x0=0.8889;y0=0.45;x1=1;y1=0.83;severity=warning;seek=0.2,0.7', z[2]

# 판정은 HyperFrames 가 준 상자가 아니라 글자 rect 로 한다 — caption-zone 은 글자를 담은 상자(폭 100% div)로 걸어서
# 가운데 글자도 오른쪽 띠에 걸린다(2026-11-11 실측: x 354~726 글자가 오른쪽 50px 띠 위반으로 나옴)
R = lambda l, t, r, b: {'rect': {'left': l, 'top': t, 'right': r, 'bottom': b}}
L = check.LIMITS
assert check.classify('top', R(100, 100, 500, 160), 1080, 1920, L) == 'error'      # 위 120 안
assert check.classify('top', R(100, 150, 500, 210), 1080, 1920, L) == 'warning'    # 120~240
assert check.classify('top', R(100, 250, 500, 300), 1080, 1920, L) is None         # 띠 밖(상자만 걸림)
assert check.classify('bottom', R(100, 1640, 900, 1700), 1080, 1920, L) == 'error'    # 아래에서 220 — 320 안
assert check.classify('bottom', R(100, 1400, 900, 1500), 1080, 1920, L) == 'warning'  # 아래에서 420 — 320~480
assert check.classify('right', R(354, 1000, 726, 1100), 1080, 1920, L) is None        # 가운데 글자 — 오탐 제거
assert check.classify('right', R(500, 1000, 980, 1100), 1080, 1920, L) == 'error'     # 버튼 열에 들어감
assert check.classify('right', R(500, 300, 1050, 400), 1080, 1920, L) is None         # 버튼 열 위(세로 45% 전)

# seek 는 영상 전체 길이에 대한 비율이다(실측: seek=.5 = 73.04초 영상의 36.52초 한 곳뿐) — 루트 아래 클립마다 가운데 시각을 비율로
ROOT = ('<div id="root" data-composition-id="main" data-start="0" data-duration="10" data-width="1080" data-height="1920">'
        '<div id="s1" class="clip" data-start="0" data-duration="4"></div><div id="s2" data-start="4" data-duration="6" data-composition-src="c/s2.html"></div>'
        '<div id="cap" data-start="0.5" data-duration="3.5"></div><audio id="a" data-start="1" data-duration="2"></audio>'
        '<div id="dup" data-start="0" data-duration="4.0"></div></div>')
assert check.seeks(ROOT) == '0.2,0.225,0.7', check.seeks(ROOT)
assert check.seeks('<div data-composition-id="main" data-width="1080" data-height="1920"></div>') == '0.5'  # 클립이 없으면 가운데 한 번
# 가로 영상은 플랫폼 UI 가 덮지 않으니 띠 없음 · 값을 0 으로 주면 그 띠를 뺀다
assert check.zones(1920, 1080) == []
assert [n for n, _ in check.zones(1080, 1920, top=0)] == ['bottom', 'right']
assert check.zones(1080, 1920, right=180)[2][1].startswith('x0=0.8333;')

# 프로젝트 크기는 루트 index.html 의 data-width/height
with tempfile.TemporaryDirectory() as td:
    (Path(td) / 'index.html').write_text('<div id="root" data-composition-id="main" data-width="1080" data-height="1920">', encoding='utf-8')
    assert check.size(Path(td)) == (1080, 1920)
print('test_check: ok')
