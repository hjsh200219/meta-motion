# meta-motion 명령 이식

기준 커밋은 `161dcc9cdebe716eabd09e1a27d9b26b47d965ef`입니다. 임시 HOME에서 기존 test_*.py 15개와 브라우저용 test_*.mjs 3개를 실행했습니다. 내레이션 정규화 자체 시험은 26/26입니다. herk 정적 검사는 원본 키트 캐시가 필요합니다.

| 명령 | 이전 파일 | 새 모듈 | 기존 시험과 대조 기준 |
|---|---|---|---|
| 인자 없음, --port, --local, --no-open | serve.py, localnet.py | gallery, meta-common/server | test_setup_local, test_export_kb, 소켓 |
| setup | setup.py, jev.py | meta-common/setup, jev | test_setup_local, 가짜 저장소와 HTTP |
| help, list, search, fields, show, order, examples, example, theme | motion.py, catalog.py | motion, catalog | test_catalog, test_animskills, 전 항목 출력 |
| fonts pick, install, list, history, templates, record, mixes 및 mixes | fonts.py | fonts | test_fonts, test_review_fixes, 임시 이력·설치 |
| add, registry, registry-add | hf.py | hf | test_hf, test_review_fixes |
| technique, dev build_cokac | cokac.py, build_cokac.py | cokac | test_cokac, 로컬 Git |
| dev animskills sync, thumbs | animskills.py | animskills | test_animskills, 출처와 그림 |
| recommend, dev eval_recommend | recommend.py, eval_recommend.py | recommend | test_recommend, test_review_fixes, 모의 Jev |
| film | film.py | film | test_film, test_review_fixes, 파일 트리 |
| narrate | narrate.py, narrate/*.mjs | narrate, normalize | test_setup_local, 정규화, 모의 Fish |
| official | official.py | official | test_official |
| check | check.py | check | test_check, test_review_fixes |
| verify, dev verify | verify.py | verify | test_verify, 합성 영상 |
| dev export_kb | export_kb.py | gallery | test_export_kb, HTML·자료 바이트 |
| dev build, build_pm, build_pm_ko, build_card_anim, fetch_posters | 동명의 .py | dev | test_build_pm, test_review_fixes |
| dev build_hf, build_hf_ko, build_hf_thumbs | 동명의 .py | dev | 레지스트리, 타임라인, 그림 |
| dev build_herk, build_herk_ko | 동명의 .py | herk | test_build_herk, HTML 바이트 |

## 기준판과 대조하는 방법

플러그인 루트에서 실행합니다. 일반 시험은 사용자 저장소와 실제 API를 쓰지 않습니다. 차등 시험은 위 커밋을 포함하는 Git 이력에서 `git show`로 필요한 소스만 복원합니다. 내려받은 소스 압축본이나 이력이 얕은 체크아웃에서는 차등 시험을 실행할 수 없습니다.

```bash
cd cli
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --release --locked -p meta-motion
cd ..
bash tests/launcher.sh
actionlint
shellcheck bin/meta-motion tests/*.sh
claude plugin validate .
(cd skills/meta-motion && node test_linebreak.mjs && node test_motion_kit.mjs && node test_text_budget.mjs)
```

다음은 macOS에서 실행한 차등 시험입니다. 기준판을 위해 Python 3.11과 Beautiful Soup, fontTools, Node.js가 필요합니다. 렌더·서체 시험에는 Chrome 계열 브라우저, ffmpeg, ffprobe, hb-shape를 씁니다. 원본 herk 키트는 고정 커밋의 `~/.cache/meta-motion/herk-edit-kit/style-library/registry.json`을 읽습니다. 캐시가 없는 개발 PC에서는 `bin/meta-motion dev build_herk sync`로 한 번 준비합니다.

```bash
cd cli
cargo test --locked -- --ignored
```

- 기준판의 시험 파일 15개는 모두 통과했습니다. test_build_herk는 캐시가 비어 있으면 시험을 생략하므로 원본 캐시를 읽기 전용으로 사용해 다시 실행했습니다. 요청 카드 애니메이션, 줄 나눔, 화면 글 예산에 사용하는 브라우저용 JS는 그대로 두었습니다. 관련 Node 시험 3개를 CI에서 함께 실행합니다.
- 카탈로그와 도움말은 실행기 이름, 임시 경로와 실행 시각을 맞춰 비교합니다. HTML·JSON은 실행할 때 읽습니다. 저장된 안내는 `preview.html`의 add·show 3곳, `anim_skills.json`의 check 1곳, `anim_herk_paper.json`·`anim_herk_glow2.json`·`herk/kit.json`의 card 각 1곳을 바꿨습니다. `tests/guidance.rs`가 기준판의 안내 7곳만 치환해 전체 바이트를 비교합니다. 외부 키트 자체의 명령은 유지합니다.
- Jev와 Fish는 로컬 HTTP 서버가 요청을 기록합니다. 모델 실행, HyperFrames의 추가·검사와 서체 등록은 시험 대역을 사용합니다. 원격 게시와 실서비스 과금이 발생하는 호출은 시험에 포함하지 않습니다.
- 세션 훅은 비동기로 실행됩니다. 캐시가 없으면 아카이브와 SHA256SUMS를 각각 최대 3초 동안 요청하고, 실패하면 버전·플랫폼별 캐시의 `last-error.log`에 마지막 오류 한 줄과 `failed-at`에 실패 시각을 기록합니다. 24시간이 지난 다음 세션에서 재시도합니다. 직접 실행은 대기 시간을 적용하지 않습니다. 전체 제한은 12초입니다. 세션에서는 Cargo를 호출하지 않습니다. 일반 실행기만 릴리스 다운로드 실패 시 로컬 빌드를 시도합니다.
- 버전은 Cargo·플러그인·마켓플레이스에서 일치해야 합니다. 릴리스 워크플로는 macOS arm64·x64, Windows x64, Linux x64의 실행 파일을 각각 검증한 뒤 태그 버전과 대조합니다.

## 기존 시험 대응

| 기준판 파일 | Rust 시험 | 비교한 동작 |
|---|---|---|
| test_animskills.py | motion::tests, recommend::differential | 키트 출처, 고정 크기, 음성 엔진, 선택 칸, 경고, 손글씨 길이, 추천 비율 |
| test_build_herk.py | herk::tests, herk::ko::tests, herk_contract | 슬롯, 잠긴 값, 파생 수치, 토큰, HTML, 내보내기 |
| test_build_pm.py | dev::tests | 프롬프트·스킬 두 형식, 엔티티, 수집 하한 |
| test_catalog.py | motion::tests, differential, contract | 카탈로그 전체, 별칭, 라이선스, 테마, CLI |
| test_check.py | check::tests, check_contract | 정적 HTML, 비결정 코드, 구간, 자막 영역, 엄격 모드 |
| test_cokac.py | cokac::tests, differential | 변환, 검색, 노트, 로컬 Git 저장소의 커밋 고정과 실패 |
| test_export_kb.py | differential::exported_bytes, contract | 전체·기본 자료, 로컬 메뉴, 잘못된 출력 경로 |
| test_film.py | film::tests, film_contract | 클립·직접 그리는 장면, 경계, 모듈, 명령 인용, 글꼴 |
| test_fonts.py | fonts::tests, fonts::install::tests, fonts_contract | 대비, 출처, 색 조합, 선택 순서, 캐시, 이력, 부분 글꼴 |
| test_hf.py | hf::tests, contract, differential | 등록 목록·그림, 제외, 호스트 HTML, 검색, 비율, 경고 |
| test_official.py | official::tests, official::differential | 이미지 이름, 설명, 주소 검사, 응답 크기, 저장 경계 |
| test_recommend.py | recommend::tests, recommend::differential | 장면, 분할, 결승, 적합도, 판단 기준, 필터 |
| test_review_fixes.py | film, server, dev, fonts, check, hf, motion, recommend | 셸 인용, PID 재사용, 수집·재생성 실패, 브랜드, 서체, 영역 배율 |
| test_setup_local.py | meta-common의 setup·server·tests/jev, contract | 키 저장·삭제·권한, 사용자·Host 확인, 필수 키, 내레이션 사용법 |
| test_verify.py | verify_contract | 합성 영상 7개에 옵션 5종, 없는 파일 1건 |
| tts-normalize.mjs 자체 시험 | normalize_contract, narrate::tests | 자체 시험 26건, 화면비와 시각, 경고, 음성 캐시·트랙 |

## 비교 결과와 호환성

- 카드 1,248장은 요청 카드 152장, 실전 예시 233장, 레지스트리 444장, 애니메이션 419장을 합친 수입니다. 기법 166개와 템플릿 18개를 더한 카탈로그 1,432개 객체를 대조했습니다. 카드별 상세·간단·필드·선택 칸·예시값 5가지와 예시 원문·템플릿·경계 입력을 합친 6,585건이 일치했습니다.
- KB 전체 내보내기 1,149개 파일과 기본 내보내기 821개 파일은 위 실행 안내를 치환한 뒤 경로와 바이트가 같습니다. herk 원본 404장에 템플릿 3종을 적용한 HTML 1,212개, 수록 카드 326장의 두 가지 값 처리 652건과 내보내기 JSON 2개를 대조했습니다.
- 서체 11종에 한글 음절 11,172개와 기본 문자 82개의 매핑을 각각 대조했습니다. 123,794회 검사에서 원본에 있던 문자의 누락은 없었습니다. `skera`는 중복된 OpenType 기능 레코드를 합칩니다. 파일 바이트와 크기가 달라도 기능 태그 집합, 글자 윤곽, 너비, 가변 축과 언어·기능·축을 바꾼 1,368회의 글자 배치 결과는 같습니다. 글꼴 줄이기에도 Python은 필요하지 않습니다.
- 글꼴 CLI 59건과 이력 파일을 대조했습니다. 기본 템플릿 18개, 조합을 적용한 테마 637개, 색 토큰 637개, 정렬 결과 7개가 일치했습니다. 외부 렌더러가 호출하던 글꼴 복사와 부분 글꼴 생성은 `bin/meta-motion fonts pick - --copy-to <폴더>`와 `bin/meta-motion fonts subset <원본> <대상> -`로 제공합니다. 대본은 표준 입력으로 받습니다.
- 정규화 457건, 추천 요청 12개, 2장면 내레이션의 모의 Fish 요청 3개와 생성 파일 8개를 대조했습니다. 내레이션에는 ffmpeg와 ffprobe가 필요합니다. Node.js는 HyperFrames와 브라우저 도구에서 사용합니다.
- 자료 생성은 카드 사양·해시·검증 2,238건, 정상 길이와 길이 조회 실패 시 생성 요청·출력·파일 8건을 대조했습니다. 요청 카드 수집의 User-Agent는 기준 환경에서 확인한 Python-urllib/3.11 값을 유지합니다.
- 렌더 전 검사에서 수록 HTML 152개, 공식 이미지 파서에서 미리보기 포함 HTML 153개, 검토 필름 5개 폴더, 렌더 뒤 검사 36건을 비교했습니다.
- 보안상 `official`은 퍼센트 디코딩 뒤 경로 구분자가 들어 있는 파일명을 거절합니다. 주소를 확인한 뒤 같은 공인 주소로 연결하기 위해 이 명령은 환경변수 프록시를 사용하지 않습니다. 내보내기 대상이 원본 자료 폴더와 같으면 파일을 교체하기 전에 거절합니다.
- 공용 크레이트의 실행 코드는 meta-slide와 같습니다. `crates/meta-common/tests/jev.rs`에서만 현재 플러그인에 맞는 기준 커밋과 경로를 선택합니다.

## 2.14.0 검증 환경

- macOS arm64에서 Cargo의 기본 시험 93건과 기본 제외 시험 23건이 통과했습니다. 기본 시험은 일반 빌드, 대상 명시 빌드, Git 이력이 없는 사본 밖에 Cargo 빌드 폴더를 둔 경우에 각각 실행했습니다. 브라우저 도구용 Node 시험은 3건입니다.
- 명령 단위 비교 35건은 표준 출력·표준 오류·종료 코드를 확인합니다. 자료 생성 실패 시 길이 기본값은 정수 15를 사용합니다. 소수 표기 15.0은 모델에 전달하는 원문을 바꾸므로 요청 바이트를 대조합니다.
- Bash 3.2 실행기 시험은 임시 HTTPS 서버와 4개 대상용 모의 압축 파일을 사용합니다. 세션 시작 때 캐시가 있으면 네트워크 요청이 없고 다운로드 실패·체크섬 불일치·설치 실패 시에도 훅은 성공으로 끝납니다.
- Windows x64는 `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`로 형 검사와 린트를 실행했습니다. Mac에서 네이티브 의존성의 C 코드에 Clang과 Zig의 Windows 헤더·아카이브 도구를 사용했습니다. Windows 네이티브 실행과 실제 HKCU 쓰기, macOS x64·Linux x64 실행은 이 환경에서 검사하지 않았습니다.
- 배포용 실행 코드에서 Python 파일을 모두 제거했습니다. 기존 내레이션 모듈 3개도 제거했습니다. 외부 키트 자체의 빌드 도구와 HyperFrames 명령은 각 원본 프로젝트의 실행 요건을 따릅니다.

## 배포와 실행 경로

- `bin/meta-motion`이 플러그인의 절대 경로를 전달합니다. 저장소 밖에 빌드한 실행 파일을 직접 실행하려면 `META_MOTION_ROOT`와 `META_PLUGIN_ROOT`를 플러그인 루트의 절대 경로로 설정하세요. 자료가 필요한 명령은 폴더를 찾지 못하면 종료 코드 1과 복구 안내를 냅니다.
- 단위 시험은 Cargo의 매니페스트 경로로, 통합 시험은 Cargo가 제공한 실행 파일과 플러그인 루트로 자료를 찾습니다. 일반 시험은 Git 이력이나 옛 인터프리터가 없어도 동작합니다. 이력 비교와 브라우저·외부 도구 시험은 `--ignored`로 분리합니다.
- HyperFrames는 `hyperframes@0.8.162`로 고정합니다. 빈 임시 npm 프로젝트에서 실행하고 검사·추가·렌더 대상은 절대 경로로 전달합니다. 작업 폴더의 패키지와 npm 설정, Node 사전 로딩 옵션을 사용하지 않습니다. 실제 npx 격리 시험은 빈 캐시에서 오프라인으로 실행합니다.
- Git은 격리된 환경에서 실행합니다. 캐시 명령만 저장소를 직접 지정하며 상위 저장소 탐색과 Git 훅을 차단합니다. 받아 오는 저장소에는 `core.symlinks=false`를 적용합니다. 레지스트리·카드·외부 키트에 있는 링크와 항목 폴더 밖의 경로는 복사하거나 읽지 않습니다. ffmpeg와 ffprobe도 임시 폴더에서 실행합니다. 출력 파일명과 JSON에 기록하는 경로는 기존 계약을 유지합니다.
- 실행기는 캐시의 링크를 거절하고 Unix에서는 플러그인 캐시 권한을 0700으로 설정합니다. 릴리스 압축 파일은 해시를 확인하고 해당 플랫폼의 실행 파일 한 개만 일반 파일로 받아들입니다.
- 일반 실행과 세션 훅이 `install.lock`으로 다운로드를 조정합니다. 다른 프로세스가 설치 중이면 훅은 바로 끝납니다. 잠금 소유자가 종료됐다면 다음 실행이 남은 잠금과 미완성 파일을 회수합니다.
- CI는 `rust-port`와 `main`의 push와 PR에서 실행합니다. Linux 빌드는 Ubuntu 22.04, macOS 배포 대상은 arm64 11.0과 x64 10.15입니다. Windows는 CRT를 정적으로 링크하고 PE의 DLL 목록에서 VC++ 런타임 의존성을 검사합니다. 네 플랫폼에서 `tests/check-platform.sh`와 `tests/smoke.sh`를 실행합니다.
