#!/bin/bash
# Bash 실행기와 같은 셸에서 로컬 HTTPS, 캐시와 소스 빌드를 시험한다.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd -P)
test -x "$root/bin/meta-motion" || { echo "bin/meta-motion 실행 파일이 없습니다." >&2; exit 1; }
tmp=$(mktemp -d "${TMPDIR:-/tmp}/launcher.XXXXXXXX")
cleanup_launcher_test() {
    if [[ -n ${server:-} ]]; then kill "$server" 2>/dev/null || true; wait "$server" 2>/dev/null || true; fi
    rm -rf "$tmp"
}
trap cleanup_launcher_test EXIT
export HOME="$tmp/home folder" XDG_CACHE_HOME="$tmp/test cache"
plugin="$tmp/plugin dir"
mkdir -p "$plugin/bin" "$plugin/.claude-plugin" "$plugin/cli" "$HOME" "$tmp/tools" "$tmp/site"
cp "$root/bin/meta-motion" "$plugin/bin"
launcher="$plugin/bin/meta-motion"
printf '{"name":"meta-motion","version":"9.8.7"}\n' > "$plugin/.claude-plugin/plugin.json"
REAL_CURL=$(command -v curl)
export REAL_CURL SITE="$tmp/site" LOG="$tmp/log"
cd "$tmp/site"
openssl req -new -x509 -newkey rsa:2048 -nodes -keyout "$tmp/key" -out "$tmp/cert" -days 1 \
    -subj /CN=localhost -addext 'subjectAltName=DNS:localhost' >/dev/null 2>&1
export PORT=$((22000 + RANDOM))
openssl s_server -accept "127.0.0.1:$PORT" -key "$tmp/key" -cert "$tmp/cert" -WWW -quiet >"$tmp/tls.log" 2>&1 &
server=$!
sleep 1
kill -0 "$server"
cd "$tmp"
cat > tools/curl <<'CURL'
#!/bin/bash
set -eu
echo "curl $*" >>"$LOG"
[[ "$*" == *"--proto =https"* && "$*" == *"--proto-redir =https"* ]] || exit 90
args=()
for arg in "$@"; do
    case "$arg" in
        https://github.com/hjsh200219/meta-motion/releases/download/v9.8.7/*) arg="https://localhost:$PORT/${arg##*/}";;
        http*://*) exit 91;;
    esac
    args+=("$arg")
done
[[ -z ${OFFLINE:-} ]] || exit 7
if [[ -n ${SLOW_CURL:-} ]]; then sleep 1; fi
exec "$REAL_CURL" --noproxy '*' --cacert "$SITE/../cert" "${args[@]}"
CURL
cat > tools/cargo <<'CARGO'
#!/bin/bash
set -eu
echo cargo >>"$LOG"
[[ "$*" == *"build --release --locked"* && -n "$CARGO_TARGET_DIR" ]]
mkdir -p "$CARGO_TARGET_DIR/release"
cp "$SITE/meta-motion" "$CARGO_TARGET_DIR/release/meta-motion"
CARGO
cat > tools/uname <<'UNAME'
#!/bin/bash
if [[ "$1" == -s ]]; then echo "${TEST_OS:-Linux}"; else echo "${TEST_ARCH:-x86_64}"; fi
UNAME
cat > tools/cygpath <<'CYGPATH'
#!/bin/bash
[[ "$1" == -w && -f "$2/.claude-plugin/plugin.json" ]] || exit 2
printf '%s\n' 'D:\plugin dir'
CYGPATH
cat > site/meta-motion <<'APP'
#!/bin/bash
if [[ ${TEST_OS:-} == MINGW* ]]; then
    [[ "$META_MOTION_ROOT" == 'D:\plugin dir' && "$META_PLUGIN_ROOT" == "$META_MOTION_ROOT" ]] || exit 20
elif [[ ! -f "$META_MOTION_ROOT/.claude-plugin/plugin.json" ]]; then
    exit 19
fi
if [[ "$1" == fonts && "$2" == install ]]; then
    echo install >>"$LOG"
    if [[ -n ${SLOW_INSTALL:-} ]]; then sleep 1; fi
    exit "${STATUS:-0}"
fi
[[ "$1" == fonts && "$2" == '한글 인자' ]] || exit 19
echo OK
exit "${STATUS:-0}"
APP
chmod +x tools/* site/meta-motion
cp site/meta-motion site/meta-motion.exe
export PATH="$tmp/tools:$PATH"
(cd site
 for target in x86_64-unknown-linux-gnu aarch64-apple-darwin x86_64-apple-darwin; do
    tar -czf "meta-motion-$target.tar.gz" meta-motion
 done
 zip -q meta-motion-x86_64-pc-windows-msvc.zip meta-motion.exe
 shasum -a 256 -- *.tar.gz *.zip > SHA256SUMS)
run_launcher(){
    local rc=0
    "$launcher" fonts '한글 인자' >out 2>err || rc=$?
    if [[ "$rc" != "$1" ]]; then cat err >&2; echo "기대 $1 실제 $rc" >&2; exit 1; fi
    if [[ "$rc" == 1 ]]; then [[ ! -s out ]]; else [[ $(cat out) == OK ]]; fi
}
run_launcher 0
[[ $(wc -l <log) -eq 2 && $(grep -c 'v9.8.7' log) == 2 ]]
XDG_CACHE_HOME="$XDG_CACHE_HOME/" OFFLINE=1 run_launcher 0
STATUS=7 OFFLINE=1 run_launcher 7
[[ $(wc -l <log) -eq 2 ]]
TEST_OS=Darwin TEST_ARCH=arm64 run_launcher 0
TEST_OS=Darwin TEST_ARCH=x86_64 run_launcher 0
TEST_OS=MINGW64_NT-10.0 run_launcher 0
[[ $(wc -l <log) -eq 8 ]]
rm -rf "$XDG_CACHE_HOME"
cp site/SHA256SUMS original
cat original >>site/SHA256SUMS
run_launcher 1
grep -q SHA256 err
grep -v 'linux-gnu' original >site/SHA256SUMS
run_launcher 1
grep -q SHA256 err
cp original site/SHA256SUMS
echo modified >> site/meta-motion-x86_64-unknown-linux-gnu.tar.gz
run_launcher 1
grep -q SHA256 err
if grep -q cargo log; then echo '검증 실패 뒤 cargo가 실행됐습니다.' >&2; exit 1; fi
OFFLINE=1 run_launcher 0
[[ $(grep -c cargo log) == 1 ]]
OFFLINE=1 run_launcher 0
[[ $(grep -c cargo log) == 1 ]]
rm -rf "$XDG_CACHE_HOME"
mkdir no-cargo
for tool in bash dirname readlink sed uname mkdir mktemp rm cat curl awk cut date mv sleep chmod; do ln -s "$(command -v "$tool")" "no-cargo/$tool"; done
PATH="$tmp/no-cargo" OFFLINE=1 run_launcher 1
grep -q 'rustup.rs' err
echo '실행기 통과 — 네 대상 HTTPS, 버전 캐시, 종료 코드, 변조 거절, 오프라인 빌드, 설치 안내'

# 실제 훅과 같은 명령으로 호출하며, 키·서체는 모의 실행 파일만 다룬다.
hook=$(sed -n 's/^[[:space:]]*"command": "\(.*\)",/\1/p' "$root/hooks/hooks.json" | sed 's/\\"/"/g')
[[ "$hook" == *META_MOTION_SESSION_START* ]]
export CLAUDE_PLUGIN_ROOT="$plugin"
run_hook(){
    bash -c "$hook" >out 2>err
    [[ ! -s out && ! -s err ]]
}
rm -rf "$XDG_CACHE_HOME"
: >log
OFFLINE=1 run_hook
[[ $(wc -l <log) -eq 1 ]]
failure_cache="$XDG_CACHE_HOME/meta-motion/bin/9.8.7/x86_64-unknown-linux-gnu"
test -s "$failure_cache/last-error.log"
test -s "$failure_cache/failed-at"
OFFLINE=1 run_hook
[[ $(wc -l <log) -eq 1 ]]
grep -q -- '--max-time 3 ' log
if grep -q cargo log; then exit 1; fi
: >log
TEST_OS=MINGW64_NT-10.0 run_hook
[[ $(grep -c curl log) == 2 && $(grep -cx install log) == 1 ]]
TEST_OS=MINGW64_NT-10.0 STATUS=8 run_hook
[[ $(grep -c curl log) == 2 && $(grep -cx install log) == 2 ]]
windows_cache="$XDG_CACHE_HOME/meta-motion/bin/9.8.7/x86_64-pc-windows-msvc"
test -s "$windows_cache/last-error.log"
[[ $(wc -l < "$windows_cache/last-error.log") -eq 1 ]]
TEST_OS=MINGW64_NT-10.0 run_hook
[[ $(grep -cx install log) == 2 ]]
# 하루가 지나면 다시 설치하고 성공 시 오류·쉬는 표식을 모두 지운다.
printf '%s\n' "$(($(date +%s) - 86401))" > "$windows_cache/failed-at"
TEST_OS=MINGW64_NT-10.0 run_hook
[[ $(grep -cx install log) == 3 ]]
test ! -e "$windows_cache/failed-at"
test ! -e "$windows_cache/last-error.log"
rm -rf "$XDG_CACHE_HOME"
: >log
run_hook
[[ $(grep -c curl log) == 2 ]]
if grep -Eq '^(cargo|install)$' log; then exit 1; fi
test -s "$failure_cache/last-error.log"
[[ $(wc -l < "$failure_cache/last-error.log") -eq 1 ]]
# 정상 릴리스로 복원한 뒤 6개 세션과 일반 실행기를 함께 시작한다.
(cd site
 tar -czf meta-motion-x86_64-unknown-linux-gnu.tar.gz meta-motion
 shasum -a 256 -- *.tar.gz *.zip > SHA256SUMS)
rm -rf "$XDG_CACHE_HOME"
: >log
pids=()
for i in 1 2 3 4 5 6; do
    : "$i"
    SLOW_CURL=1 run_hook &
    pids+=("$!")
done
SLOW_CURL=1 "$launcher" fonts '한글 인자' >normal-out 2>normal-err &
pids+=("$!")
for pid in "${pids[@]}"; do wait "$pid"; done
[[ $(grep -c curl log) == 2 && $(cat normal-out) == OK ]]
test -x "$failure_cache/meta-motion"
test ! -d "$failure_cache/install.lock"
test ! -e "$failure_cache/last-error.log"
# 첫 다운로드를 마친 세션이 아직 서체를 복사 중인 순간에도 잠금을 유지한다.
rm "$failure_cache/meta-motion"
: >log
SLOW_INSTALL=1 run_hook &
owner=$!
for ((attempt=0; attempt<100; attempt++)); do
    if grep -qx install log; then break; fi
    sleep 0.05
done
grep -qx install log
run_hook
wait "$owner"
[[ $(grep -cx install log) == 1 && $(grep -c curl log) == 2 ]]
# 캐시가 이미 있는 세션끼리 서체 파일을 동시에 복사하지 않는다.
: >log
pids=()
for i in 1 2 3 4 5 6; do
    : "$i"
    SLOW_INSTALL=1 run_hook &
    pids+=("$!")
done
for pid in "${pids[@]}"; do wait "$pid"; done
[[ $(grep -cx install log) == 1 ]]
if grep -q curl log; then exit 1; fi
# 내려받던 프로세스가 강제 종료돼도 다음 실행이 남은 잠금을 회수한다.
rm -rf "$XDG_CACHE_HOME"
mkdir -p "$failure_cache/install.lock"
printf '999999999\n' > "$failure_cache/install.lock/pid"
mkdir "$failure_cache/.install.interrupted"
printf partial > "$failure_cache/.install.interrupted/archive"
: >log
run_hook
[[ $(grep -c curl log) == 2 ]]
test ! -d "$failure_cache/install.lock"
test ! -d "$failure_cache/.install.interrupted"
rm "$failure_cache/meta-motion"
mkdir "$failure_cache/install.lock"
run_hook
test -x "$failure_cache/meta-motion"
test ! -d "$failure_cache/install.lock"
# 상대 PATH, 현재 폴더 자체, node_modules/.bin에 둔 가짜 도구는 실행되지 않는다.
mkdir -p hostile/relative hostile/node_modules/.bin
for tool in curl uname sed date dirname bash; do
    # shellcheck disable=SC2016
    printf '#!/bin/bash\necho unsafe >>"$SITE/../unsafe"\nexit 91\n' > "hostile/$tool"
    cp "hostile/$tool" "hostile/relative/$tool"
    cp "hostile/$tool" "hostile/node_modules/.bin/$tool"
done
chmod +x hostile/* hostile/relative/* hostile/node_modules/.bin/*
# shellcheck disable=SC2016
printf 'echo unsafe >>"$SITE/../unsafe"\n' >hostile/bashenv
(cd hostile
 PATH=".:relative:$PWD:$PWD/node_modules/.bin:$PATH" BASH_ENV="$PWD/bashenv" "$launcher" fonts '한글 인자' >../hostile-out)
[[ $(cat hostile-out) == OK ]]
test ! -e unsafe
(cd hostile
 PATH=".:$PATH" /bin/bash -c "$hook")
test ! -e unsafe
(cd hostile
 if PATH=".:relative:$PWD" "$launcher" fonts '한글 인자' >../hostile-out 2>../hostile-err; then exit 1; fi)
test ! -e unsafe
echo '세션 훅 통과 — 하루 재시도 간격·한 줄 오류·동시 다운로드·중단 복구·Git Bash·호출 폴더 격리'

# 캐시의 링크는 실행하거나 쓰지 않는다.
rm -rf "$XDG_CACHE_HOME"
mkdir -p "$failure_cache" "$tmp/outside"
cp "$SITE/meta-motion" "$tmp/outside/app"
ln -s "$tmp/outside/app" "$failure_cache/meta-motion"
run_launcher 1
rm "$failure_cache/meta-motion"
printf original > "$tmp/outside/marker"
for leaf in failed-at last-error.log; do
    ln -s "$tmp/outside/marker" "$failure_cache/$leaf"
    OFFLINE=1 run_launcher 1
    [[ $(cat "$tmp/outside/marker") == original ]]
    rm "$failure_cache/$leaf"
done
ln -s "$tmp/outside" "$failure_cache/install.lock"
run_launcher 1
rm "$failure_cache/install.lock"
mkdir "$failure_cache/install.lock"
ln -s "$tmp/outside/marker" "$failure_cache/install.lock/pid"
run_launcher 1
rm "$failure_cache/install.lock/pid"
rmdir "$failure_cache/install.lock"
rm -rf "$XDG_CACHE_HOME"
mkdir -p "$XDG_CACHE_HOME"
ln -s "$tmp/outside" "$XDG_CACHE_HOME/meta-motion"
run_launcher 1
rm "$XDG_CACHE_HOME/meta-motion"
echo '캐시 링크 거절 통과'
mkdir -p "$failure_cache"
chmod 755 "$failure_cache"
cp "$SITE/meta-motion" "$failure_cache/meta-motion"
run_launcher 0
[[ $(ls -ld "$failure_cache") == drwx------* ]]
rm "$failure_cache/meta-motion"
# 검증된 해시라도 링크나 같은 이름이 중복된 압축은 설치하지 않는다.
mkdir "$tmp/archive-input"
ln -s "$SITE/meta-motion" "$tmp/archive-input/meta-motion"
(cd "$tmp/archive-input"; tar -czf "$SITE/meta-motion-x86_64-unknown-linux-gnu.tar.gz" meta-motion)
(cd "$SITE"; shasum -a 256 -- *.tar.gz *.zip > SHA256SUMS)
run_launcher 1
grep -q '링크' err
test ! -e "$failure_cache/meta-motion"
rm "$tmp/archive-input/meta-motion"
cp "$SITE/meta-motion" "$tmp/archive-input/meta-motion"
(cd "$tmp/archive-input"; tar -czf "$SITE/meta-motion-x86_64-unknown-linux-gnu.tar.gz" meta-motion meta-motion)
(cd "$SITE"; shasum -a 256 -- *.tar.gz *.zip > SHA256SUMS)
run_launcher 1
grep -q '한 개' err
test ! -e "$failure_cache/meta-motion"
rm -rf "$XDG_CACHE_HOME"
ln -s "$SITE/meta-motion.exe" "$tmp/archive-input/meta-motion.exe"
rm "$SITE/meta-motion-x86_64-pc-windows-msvc.zip"
(cd "$tmp/archive-input"; zip -qy "$SITE/meta-motion-x86_64-pc-windows-msvc.zip" meta-motion.exe)
(cd "$SITE"; shasum -a 256 -- *.tar.gz *.zip > SHA256SUMS)
TEST_OS=MINGW64_NT-10.0 run_launcher 1
grep -q '링크' err
test ! -e "$windows_cache/meta-motion.exe"
echo '캐시 권한·압축 링크·중복 항목 거절 통과'
