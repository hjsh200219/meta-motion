#!/bin/bash
# 독립 작업 폴더에서 릴리스 실행 파일과 Git Bash 실행기로 자료·파일 생성을 확인한다.
set -euo pipefail
target=${1:?target}
root=$(cd "$(dirname "$0")/.." && pwd -P)
exe=meta-motion
if [[ "$target" == x86_64-pc-windows-msvc ]]; then exe=meta-motion.exe; fi
binary=${2:-"$root/cli/target/$target/release/$exe"}
binary=$(cd "$(dirname "$binary")" && pwd -P)/$(basename "$binary")
mkdir -p "$root/.port"
work=$(mktemp -d "$root/.port/smoke.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/home" "$work/project"
native_root=$root
native_home=$work/home
native_history=$work/history.jsonl
if [[ "$exe" == meta-motion.exe ]]; then
    native_root=$(cygpath -w "$root")
    native_home=$(cygpath -w "$work/home")
    native_history=$(cygpath -w "$work/history.jsonl")
fi
run_cli() {
    env HOME="$native_home" USERPROFILE="$native_home" LOCALAPPDATA="$native_home" APPDATA="$native_home" \
        META_MOTION_ROOT="$native_root" META_PLUGIN_ROOT="$native_root" META_MOTION_HISTORY="$native_history" \
        JEV_API_KEY=fixture-only-0123456789 FISH_AUDIO_API_KEY=fixture-only-0123456789 \
        "$binary" "$@"
}
cd "$work"
version=$(jq -er '.version' "$root/.claude-plugin/plugin.json" | tr -d '\r')
run_cli help > help.txt
grep -q 'meta-motion' help.txt
run_cli fonts templates > templates.json
jq -e '(.templates | length) == 18 and (.catalog | length) == 21' templates.json
run_cli fields I02 > fields.txt
grep -q '^I02 ' fields.txt
run_cli show I02 -v > show.txt
grep -q '1080x1920' show.txt
run_cli setup --check > keys.txt
grep -q 'JEV_API_KEY' keys.txt
grep -q 'FISH_AUDIO_API_KEY' keys.txt
printf '<!doctype html><meta charset="utf-8"><h1>테스트</h1>\n' > project/index.html
run_cli check project --no-zone --json > check.json
jq -e '(.determinism | length) == 0 and .zones == {}' check.json
cat > rec.json <<'REC'
{"ratio":"세로","low":0.5,"scenes":[{"scene":"설치 확인","low":false,"picks":[{"code":"T03","name":"쇼츠 3초 훅","cat":"타이틀","src":"card","fit":0.8,"p":0.4}]}]}
REC
run_cli film rec.json --durs 3 --template navy-lime --out film > film.txt
jq -e '(.plan | length) == 3 and .size == [1080,1920]' film/plan.json
test -s film/batch.json
test -s film/split.sh
run_cli dev export_kb kb > export.txt
test -s kb/index.html
test -s kb/motion.json
run_cli dev normalize --self-test > normalize.txt
grep -q '26/26' normalize.txt
# 조회와 생성 시험은 사용자 서체 설치·등록을 호출하지 않는다.
test ! -d "$work/home/Library/Fonts"
test ! -d "$work/home/Microsoft/Windows/Fonts"
test ! -d "$work/home/.local/share/fonts"
if [[ "$exe" == meta-motion.exe ]]; then
    cache_home="$work/test cache"
    cache="$cache_home/meta-motion/bin/$version/$target"
    mkdir -p "$cache" "$work/no-network"
    cp "$binary" "$cache/$exe"
    for tool in curl cargo; do
        printf '#!/bin/bash\nexit 1\n' > "$work/no-network/$tool"
        chmod +x "$work/no-network/$tool"
    done
    env -u META_MOTION_ROOT -u META_PLUGIN_ROOT \
        HOME="$native_home" USERPROFILE="$native_home" XDG_CACHE_HOME="$cache_home" \
        PATH="$work/no-network:$PATH" bash "$root/bin/meta-motion" fonts templates > cached.json
    cmp templates.json cached.json
fi
printf '실행 시험 통과 %s · 버전 %s\n' "$target" "$version"
