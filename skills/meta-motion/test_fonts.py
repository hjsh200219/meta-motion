#!/usr/bin/env python3
"""fonts.py 점검(네트워크 없음) — 템플릿 글자 대비·서체 파일·라이선스·키워드 대체 경로. 실행: python3 test_fonts.py"""
import os
import tempfile
TMP = tempfile.mkdtemp()
os.environ["META_MOTION_HISTORY"] = os.path.join(TMP, "history.jsonl")   # 사용자 실제 이력을 건드리지 않는다
from fonts import (CATALOG, FONT_DIR, FONTS, TEMPLATE_MIN_CONF, TEMPLATES, TONE_TEMPLATE, choose_template, load_history,
                   pick, record, series_template)


def lum(h):
    c = [int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    c = [x / 12.92 if x <= 0.03928 else ((x + 0.055) / 1.055) ** 2.4 for x in c]
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]


def cr(a, b):
    a, b = sorted([lum(a), lum(b)], reverse=True)
    return (a + 0.05) / (b + 0.05)


KEYS = {"name", "tone", "font", "caption_font", "title_scale", "band", "bg", "text", "sub", "accent", "accent_shape", "on_accent",
        "stroke", "chip", "photo", "source", "criteria", "color"}
assert len(TEMPLATES) >= 18
for tid, t in TEMPLATES.items():
    assert set(t) == KEYS, (tid, set(t) ^ KEYS)
    assert t["font"] in CATALOG and t["caption_font"] in CATALOG and t["tone"] in FONTS, tid
    assert t["caption_font"] not in ("gasoek-one", "black-han-sans", "nanum-brush"), (tid, "장식 서체는 자막에서 뭉개진다")
    # 제목 글자는 그 글자가 실제로 놓이는 면(상자 > 외곽선 > 띠)과 잰다
    under = t["chip"] or t["stroke"] or t["band"]
    assert under, f"{tid}: 띠·상자·외곽선이 모두 없다"
    assert cr(t["text"], under) >= 7, (tid, "제목", round(cr(t["text"], under), 2))
    assert cr(t["accent"], under) >= 4.5, (tid, "강조 글자", round(cr(t["accent"], under), 2))
    assert cr(t["on_accent"], t["accent_shape"]) >= 3, (tid, "강조 면 위 글자", round(cr(t["on_accent"], t["accent_shape"]), 2))
    if not t["photo"]:
        assert cr(t["sub"], t["bg"]) >= 4.5, (tid, "보조 글자", round(cr(t["sub"], t["bg"]), 2))
    else:
        assert t["stroke"], f"{tid}: 사진 위 글자는 외곽선이 필요하다"
assert set(TONE_TEMPLATE) == set(FONTS) and set(TONE_TEMPLATE.values()) <= set(TEMPLATES)
assert len({t["font"] for t in TEMPLATES.values()}) >= 10                 # 템플릿마다 서체도 다양하게

# 서체 파일과 라이선스 파일이 모두 있다
for fid, f in CATALOG.items():
    assert os.path.exists(os.path.join(FONT_DIR, f["file"])), (fid, f["file"])
    family = f["file"].split("-")[0]                                     # Pretendard-Black.otf → OFL-Pretendard.txt
    assert os.path.exists(os.path.join(FONT_DIR, f"OFL-{family}.txt")), (fid, family)

# 템플릿 결정: 지정 > Jev(확신 ≥ 문턱) > 분위기 기본 · 기본이 제외 목록이면 Jev 답 유지
assert TEMPLATE_MIN_CONF == 0.6
assert choose_template("white-red", "navy-lime", 0.99, "info") == ("white-red", "user")
assert choose_template(None, "navy-lime", 0.6, "info") == ("navy-lime", "jev")
assert choose_template(None, "navy-lime", 0.59, "info") == ("light-teal", "low-confidence")
assert choose_template(None, "navy-lime", 0.3, "info", exclude=("light-teal",)) == ("navy-lime", "jev")
assert choose_template(None, None, 0.0, "casual") == ("yellow-black", "tone-default")

# Jev 없이(키워드 판정) 분위기 기본 템플릿으로 떨어진다 · 지정이 판정보다 우선한다
r = pick("신고 절차와 수수료 안내", use_jev=False)
assert r["judge"] == "keyword" and r["template"] == TONE_TEMPLATE[r["tone"]] and r["palette"] == TEMPLATES[r["template"]]
r = pick("아무 글", use_jev=False, template_id="navy-lime")
assert r["template"] == "navy-lime" and r["file"] == CATALOG[TEMPLATES["navy-lime"]["font"]]["file"]
r = pick("아무 글", use_jev=False, template_id="navy-lime", font_id="jua")
assert r["template"] == "navy-lime" and r["file"] == CATALOG["jua"]["file"] and r["caption_font"]["file"] == CATALOG["jua"]["file"]
with tempfile.TemporaryDirectory() as d:                                  # 제목·자막 서체가 모두 작업 폴더로 복사된다
    r = pick("성수에서 줄 서는 신상", use_jev=False, template_id="black-neon", copy_to=d)
    assert os.path.exists(r["file_path"]) and os.path.exists(r["caption_font"]["file_path"])
    assert r["file"] != r["caption_font"]["file"]

# 이력: 시리즈 일치 > 비슷한 이전 영상(확신 ≥ 문턱) > Jev 템플릿 · 사용자 제외는 이력보다 앞선다
assert choose_template(None, "navy-lime", 0.99, "info", series_hit=("ai-daily-1", "black-red")) == ("black-red", "series:ai-daily-1")
assert choose_template(None, "navy-lime", 0.99, "info", similar=("pc-1", "white-red", 0.6)) == ("white-red", "similar:pc-1")
assert choose_template(None, "navy-lime", 0.99, "info", similar=("pc-1", "white-red", 0.59)) == ("navy-lime", "jev")
assert choose_template(None, "navy-lime", 0.99, "info", exclude=("black-red",), series_hit=("a", "black-red")) == ("navy-lime", "jev")
assert choose_template("light-teal", None, 0, "info", series_hit=("a", "black-red")) == ("light-teal", "user")
assert load_history() == []                                                # 원장이 없으면 빈 이력 · 기존 동작 그대로
record("ai-daily-1", "black-red", "오늘의 AI 소식 첫째", title="AI 데일리 1", series="ai-daily")
record("pc-1", "white-red", "필첵 복약 알림 소개", title="필첵 알림")
record("ai-daily-1", "navy-lime", "다시 렌더", title="AI 데일리 1", series="ai-daily")   # 같은 slug 는 마지막 기록
h = load_history()
assert [r["slug"] for r in h] == ["pc-1", "ai-daily-1"] and h[-1]["template"] == "navy-lime"
assert series_template("ai-daily", h) == ("ai-daily-1", "navy-lime") and series_template("other", h) is None
r = pick("오늘의 AI 소식 둘째", use_jev=False, series="ai-daily")      # 시리즈 일치는 Jev 없이 정해진다
assert r["template"] == "navy-lime" and r["template_how"] == "series:ai-daily-1"

# similar_options: 이력이 커도 Jev 보기 글자 상한 안 · 시리즈는 최신 한 편만
from fonts import similar_options, SIMILAR_BUDGET
big = [{"slug": f"s{i}", "title": f"제목{i}", "summary": "가" * 400, "series": "recipe" if i % 2 else None} for i in range(200)]
o = similar_options(big)
assert sum(len(v) for v in o.values()) <= SIMILAR_BUDGET
assert [k for k in o if k.startswith("s") and int(k[1:]) % 2] == ["s199"]          # 시리즈 recipe 는 최신 한 편
assert list(o)[-1] == "s199" and "s198" in o                                        # 최신부터 담고 순서는 오래된 것 → 최신

# templates: 다른 렌더러가 읽는 JSON — 템플릿 전부와 서체 절대 경로
import contextlib, io, json
from fonts import main
buf = io.StringIO()
with contextlib.redirect_stdout(buf):
    assert main(["fonts.py", "templates"]) == 0
d = json.loads(buf.getvalue())
assert set(d["templates"]) == set(TEMPLATES) and d["min_conf"] == TEMPLATE_MIN_CONF
assert all(os.path.isabs(f["src"]) and os.path.exists(f["src"]) for f in d["catalog"].values())

# 색 조합 637종(data/color_mixes.json) — 템플릿 18종 위에 색만 갈아 끼우는 층
import fonts
mixes = fonts.load_mixes()
assert len(mixes) == 637 and sum(m["pick"] for m in mixes.values()) == 48 and all(k.startswith("mix-") for k in mixes)
assert not set(mixes) & set(TEMPLATES) and len(TEMPLATES) == 18 and set(d["templates"]) == set(TEMPLATES)   # 발행 릴스가 읽는 templates 는 그대로다
usable = {k for k, m in mixes.items() if fonts.mix_usable(m)}
assert {mixes[k]["mood"] for k in usable} == set(fonts.MIX_MOOD) and len(usable) > 400
for k in usable:   # 자동으로 고르는 것은 위 템플릿과 같은 대비 기준을 넘는다
    t = fonts.mix_tokens(mixes[k])
    assert t["bg"] == t["band"] == mixes[k]["colors"][0], k
    assert cr(t["text"], t["bg"]) >= 7 and cr(t["accent"], t["bg"]) >= 4.5 and cr(t["sub"], t["bg"]) >= 4.5 and cr(t["on_accent"], t["accent_shape"]) >= 4.5, (k, t)
# 서체·배율은 템플릿, 색은 조합 · 사용자 색 문장은 여전히 먼저다
base, th = fonts.resolve_theme("navy-lime"), fonts.resolve_theme("navy-lime", mix="mix-deep-042")
assert th["title_font"] == base["title_font"] and th["mix"] == "mix-deep-042" and "mix" not in base
assert th["tokens"]["bg"] == "#0B3B3C" and th["tokens"]["accent_shape"] == "#FF6A2B" and "주황" in th["color"]
assert fonts.resolve_theme("navy-lime", color="빨강과 흰색", mix="mix-deep-042")["color"] == "빨강과 흰색"
assert fonts.resolve_theme("navy-lime+mix-deep-042") == th                                              # 템플릿 id 만 넘기는 경로(스타일 카드)용 합친 표기
import build_herk
assert build_herk.theme_of("navy-lime+mix-deep-042")[1] == th["tokens"]["accent"] and build_herk.deep_of("navy-lime+mix-deep-042")[0] == "#041718"
for bad in (("photo-cyan-quiz", "mix-deep-042"), ("navy-lime", "mix-없음")):   # 사진 위 글자 템플릿은 외곽선 색이라 갈지 않는다
    try:
        fonts.resolve_theme(bad[0], mix=bad[1]); raise AssertionError(bad)
    except SystemExit:
        pass
# pick: 인자가 없으면 예전 그대로 · auto 는 분위기 안에서 최근에 안 쓴 것 · 같은 시리즈는 같은 조합
r = pick("신고 절차와 수수료 안내", use_jev=False)
assert "mix" not in r and r["palette"] == TEMPLATES[r["template"]]
a = pick("신고 절차와 수수료 안내", use_jev=False, mix="auto")
assert a["mix"] in usable and a["palette"]["bg"] == mixes[a["mix"]]["colors"][0] and a["file"] == r["file"] and a["mix_how"] == "tone"
assert a["mix"] == pick("신고 절차와 수수료 안내", use_jev=False, mix="auto")["mix"] and len(a["mix_candidates"]) == 3
record("mix-1", a["template"], "안내", title="안내 1", series="guide", mix=a["mix"])
assert pick("신고 절차와 수수료 안내", use_jev=False, mix="auto")["mix"] != a["mix"]                    # 방금 쓴 조합은 건너뛴다
s = pick("전혀 다른 글", use_jev=False, series="guide", mix="auto")
assert s["mix"] == a["mix"] and s["mix_how"] == "series:mix-1"
assert pick("전혀 다른 글", use_jev=False, series="guide")["palette"] == TEMPLATES[a["template"]]        # auto 를 안 준 호출은 조합을 모른다
assert pick("오늘의 AI 소식 셋째", use_jev=False, series="ai-daily", mix="auto").get("mix") is None         # 색 조합 없이 이어 온 시리즈는 색을 바꾸지 않는다
assert pick("글", use_jev=False, template_id="photo-cyan-quiz", mix="auto").get("mix") is None
assert pick("글", use_jev=False, template_id="navy-lime", mix="mix-blue-001")["mix_how"] == "user"
seen = {}
class FakeJev:
    choice = staticmethod(lambda ins, crit: crit)
    def ask(self, text, q, timeout_s=60): seen.update(q); return q
    def choice_of(self, a, k): return ({"tone": "info", "template": "navy-lime", "mood": "deep"}.get(k), 0.9)
real, fonts.load_jev = fonts.load_jev, lambda: FakeJev()
j = pick("와인 살롱 이야기", mix="auto"); assert j["mix"].startswith("mix-deep-") and j["mix_how"] == "jev" and set(seen["mood"]) == set(fonts.MIX_MOOD)
seen.clear(); pick("와인 살롱 이야기"); assert "mood" not in seen                                           # 발행 릴스 호출은 질문도 그대로다
fonts.load_jev = real
buf = io.StringIO()
with contextlib.redirect_stdout(buf):
    assert main(["fonts.py", "mixes", "deep"]) == 0
assert buf.getvalue().count("mix-deep-") == 96
print('ok')
