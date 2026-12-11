[English](README.md) · 한국어

<p align="center">
  <img src="docs/images/icon.png" width="128" height="128" alt="TokenCat 앱 아이콘">
</p>

<h1 align="center">TokenCat</h1>

<p align="center">
  <b>이 컴퓨터의 모든 AI 에이전트와 LLM 앱이 지금 무엇을 하는지<br>메뉴 막대·알림 영역의 픽셀 고양이가 알려 줍니다.</b>
</p>

<p align="center">
  <a href="https://github.com/seuput-inc/TokenCat/releases/latest"><img alt="최신 릴리스" src="https://img.shields.io/github/v/release/seuput-inc/TokenCat?style=flat-square&label=release&color=4b55c8"></a>
  <img alt="Rust · Tauri v2" src="https://img.shields.io/badge/Rust-Tauri%20v2-3b4252?style=flat-square">
  <img alt="macOS · Windows" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows-4b55c8?style=flat-square">
  <img alt="개인정보: 로컬 데이터" src="https://img.shields.io/badge/privacy-local%20data-4b55c8?style=flat-square">
  <a href="LICENSE"><img alt="MIT 라이선스" src="https://img.shields.io/badge/license-MIT-3b4252?style=flat-square"></a>
</p>

<p align="center">
  <a href="https://github.com/seuput-inc/TokenCat/releases/latest/download/TokenCat-macOS.zip"><img alt="macOS용 내려받기" src="https://img.shields.io/badge/Download-macOS-4b55c8?style=for-the-badge"></a>
  &nbsp;
  <a href="https://github.com/seuput-inc/TokenCat/releases/latest/download/TokenCat-Windows.zip"><img alt="Windows용 내려받기" src="https://img.shields.io/badge/Download-Windows%2010%2F11-3b4252?style=for-the-badge"></a>
  <br>
  <sub>무료 오픈 소스 · <a href="#설치">설치</a> · <a href="#v0x에서-업데이트">v0.x에서 업데이트</a></sub>
</p>

<p align="center">
  <img src="app/previews/flyout-dark.png" width="320" alt="어두운 테마의 TokenCat v2 트레이 플라이아웃: 고양이 기분, 출처·상태가 붙은 실시간 세션, 출력 토큰">
  &nbsp;
  <img src="app/previews/dashboard-light-en.png" width="460" alt="밝은 테마의 TokenCat v2 대시보드(영어)">
</p>

<p align="center">
  <img src="app/previews/widget-dark.png" width="380" alt="어두운 테마의 TokenCat 플로팅 미니 위젯">
  &nbsp;
  <img src="app/previews/widget-light.png" width="380" alt="밝은 테마의 TokenCat 플로팅 미니 위젯">
</p>

<p align="center">
  <img src="app/previews/cat-skins.png" width="560" alt="TokenCat 고양이 스킨 4종">
</p>

<p align="center">
  <a href="#감지하는-것">감지</a> ·
  <a href="#개인정보와-정직한-수치">개인정보</a> ·
  <a href="#설치">설치</a> ·
  <a href="#v0x에서-업데이트">v0.x에서 업데이트</a> ·
  <a href="#구조">구조</a> ·
  <a href="#개발">개발</a> ·
  <a href="#릴리스">릴리스</a>
</p>

---

코딩 에이전트 몇 개, IDE 어시스턴트, LLM API를 부르는 파이썬 스크립트를 함께 돌리다 보면 어느 것이 일하고 있고 어느 것이 내 답을 기다리는지 놓치기 쉽습니다. TokenCat은 이 모두를 트레이 아이콘 하나에 모읍니다. 고양이가 걸으면 작업 중이고, 나를 바라보면 입력이 필요한 세션이 있다는 뜻입니다. 누르면 세션별 상태와 출력 토큰, 그리고 실제로 측정된 경우에만 현재 속도를 보여 줍니다.

**TokenCat v2**는 새로 쓴 버전입니다. Rust로 만든 중앙 허브 하나가 모든 출처를 하나의 세션 목록으로 모으고, 네이티브 Tauri v2 앱(macOS 메뉴 막대, Windows 알림 영역)이 이를 보여 줍니다. 같은 릴리스가 설치된 모든 v0.x를 그 자리에서 업데이트합니다.

## 감지하는 것

TokenCat은 지원 앱 목록이 없어도 LLM과 통신하는 프로그램을 알아챕니다. 허브에는 네 가지 출처가 들어오며, 위에서부터 자세한 순입니다.

| 출처 | 얻는 정보 | 방법 |
|---|---|---|
| **알려진 에이전트** | 세션, 제목, 상태, 토큰 사용량 | Claude Code, Codex, omp, Antigravity의 로컬 세션 로그(Windows에서는 실행 중인 WSL 배포판의 홈도 포함)와 Momo CLI 세션 목록 |
| **GenAI OpenTelemetry** | 계측된 모든 앱의 토큰 사용량과 실측 속도 | `http://127.0.0.1:16493/v1/{logs,metrics,traces}`로 받는 OTLP/HTTP JSON. `gen_ai.*` 시맨틱 규약과 Claude Code·Codex·Gemini CLI·Qwen Code 속성 이름을 해석합니다 |
| **로컬 이벤트 푸시** | 내 스크립트가 알리고 싶은 것 | `POST http://127.0.0.1:16493/v1/events` — `curl` 한 줄이면 됩니다(아래) |
| **OS 수준 LLM 연결** | 그 밖의 모든 프로그램을 "`<프로세스>` · AI 작업 중"으로 | 알려진 LLM API 호스트(Anthropic, OpenAI, Google, OpenRouter, xAI, DeepSeek, Groq, Mistral 등)나 로컬 런타임(Ollama `11434`, LM Studio `1234`, `11435`)과 맺은 TCP 연결을 소유 프로세스와 연결합니다. 패킷 캡처, TLS 가로채기, 관리자 권한이 없습니다 |

OpenTelemetry GenAI 내보내기를 허브로 향하게 하면 됩니다.

```sh
export OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:16493
export OTEL_EXPORTER_OTLP_PROTOCOL=http/json
```

어떤 스크립트에서든 이벤트를 보낼 수도 있습니다.

```sh
curl -s http://127.0.0.1:16493/v1/events -H 'content-type: application/json' \
  -d '{"session_id": "nightly-eval", "provider": "my-agent", "state": "working", "output_tokens": 120}'
```

허브 고유 이벤트, `{"events": [...]}` 묶음, 배열도 받습니다. 푸시된 이벤트는 항상 로컬 푸시로 표시되어 로그 파서나 OTLP보다 앞설 수 없습니다. 허브 API는 `GET /v1/health`, `GET /v1/snapshot`, 실시간 `GET /v1/stream`(Server-Sent Events)도 제공합니다.

## 개인정보와 정직한 수치

- **로컬 전용.** 허브는 루프백(`127.0.0.1:16493`)에서만 듣고, 루프백이 아닌 바인드·`Host` 헤더·로컬이 아닌 브라우저 `Origin`을 거부합니다. 아무것도 업로드하지 않으며, 인터넷은 GitHub에서 업데이트를 확인할 때만 씁니다(끌 수 있습니다).
- **프롬프트를 저장하지 않음.** 세션에는 개수, 상태, 라벨, 호스트 이름만 있고 프롬프트·응답 본문을 담을 필드가 없습니다. OTLP 속성은 허용 목록으로만 읽고, 프롬프트·완성·메시지 키(`gen_ai.prompt*`, `gen_ai.completion*`, `gen_ai.input.messages` 등)는 명시적으로 버립니다. 엔드포인트는 호스트 이름만 남기므로 URL 경로·쿼리·자격 증명이 스냅샷에 들어가지 않습니다.
- **정직한 측정.** tok/s 속도는 실제로 측정된 경우(스트리밍, OTLP, 텔레메트리 시간에서 기간과 출력 토큰이 모두 양수일 때)에만 표시합니다. 로그 타임스탬프로 추정하지 않으며, OS에서 감지한 세션에는 사용량이 없습니다. 측정하지 못한 값은 `—`로 둡니다.
- **읽기만 합니다.** 에이전트 설정을 고치지 않습니다. v0.x 설정은 한 번 읽어 가져올 뿐입니다.

## 설치

[최신 릴리스 페이지](https://github.com/seuput-inc/TokenCat/releases/latest)에 있으며, 릴리스 노트에 모든 파일의 SHA-256이 있습니다.

### macOS

Apple silicon과 Intel Mac(universal 바이너리).

1. **TokenCat-macOS.zip**을 내려받아 풀고 `TokenCat.app`을 **응용 프로그램** 폴더로 옮깁니다.
2. Apple 공증이 없는 ad-hoc 서명 앱이라 한 번 허용해야 합니다. macOS 15 이상은 앱을 연 뒤 **시스템 설정 › 개인정보 보호 및 보안 › 그래도 열기**, 이전 버전은 앱을 Control-클릭하고 **열기**를 고릅니다.

### Windows

Windows 10과 11(x64). 설치 프로그램은 없습니다. Microsoft Edge WebView2 런타임을 쓰며, Windows 11에는 기본으로 들어 있습니다.

1. **TokenCat-Windows.zip**(`TokenCat.exe`, `LICENSE`)을 `%LOCALAPPDATA%\Programs\TokenCat`에 풀고 그곳에서 `TokenCat.exe`를 실행합니다. 압축 파일 안이나 임시 폴더에서 실행하면 스스로 업데이트할 수 없습니다.
2. 코드 서명이 없는 앱이라 SmartScreen이 뜨면 **추가 정보 › 실행**을 누릅니다. Windows 11에서 스마트 앱 컨트롤이 켜져 있으면 서명하지 않은 앱은 실행되지 않습니다.
3. Windows 11은 새 트레이 아이콘을 **^** 안에 넣습니다. 고양이를 작업 표시줄로 끌어 두면 계속 보입니다.

### 설정과 데이터

| | Windows | macOS |
|---|---|---|
| v2 설정 | `%LOCALAPPDATA%\TokenCat\v2-config.json` | `~/Library/Application Support/TokenCat/v2-config.json` |

설정 화면에서 OS 감지, OTLP 수집, Momo 수집기, 자동 업데이트 확인을 켜고 끄며 언어(한국어/영어)를 고릅니다. 유휴·만료 시간과 에이전트 홈 환경변수 재정의(`idle_timeout_secs`, `stale_timeout_secs`, `env_overrides`)는 같은 파일에 있습니다.

## v0.x에서 업데이트

할 일이 없습니다. v2 릴리스가 게시되면 TokenCat 0.9.0 이상은 다른 업데이트와 똑같이(**업데이트** 버튼 또는 자동 확인) v2를 제안합니다. v2가 v0.x 업데이터가 검증하는 릴리스 계약을 그대로 지키기 때문입니다.

- 같은 태그 형식(`v<X.Y.Z>`), 자산 이름(`TokenCat-macOS.zip`, `TokenCat-Windows.zip`, 0.18.1 이하 Mac 앱용 `TokenCat.zip`), zip 구성(최상위 `TokenCat.app`, 평평한 `TokenCat.exe` + `LICENSE`);
- 같은 식별·버전 검사: macOS는 번들 ID `dev.seuput.TokenCat`과 `CFBundleShortVersionString`, Windows는 `ProductVersion`, universal이며 코드 서명이 유효한 번들, 모든 자산의 GitHub SHA-256 digest.

앱은 같은 자리(`/Applications/TokenCat.app` 또는 `%LOCALAPPDATA%\Programs\TokenCat\TokenCat.exe`)에서 교체되어 다시 실행되고, v2가 v0.x 업데이트의 잔여 파일(`TokenCat.exe.old`, `TokenCat.update\`)을 정리합니다. 언어와 자동 업데이트 설정은 v0.x에서 한 번 가져오며 v0.x 파일은 읽기만 합니다. v0.x가 클라이언트에 추가한 OTLP 설정은 v2도 같은 `127.0.0.1:16493`에서 들으므로 그대로 동작합니다. v2 자체 업데이트도 같은 방식이며, SHA-256 검증은 필수이고 백업과 롤백을 합니다.

## 구조

```text
                 ┌──────────────── tokencat-daemon (CentralRuntime) ────────────────┐
 에이전트 로그 ► │ tokencat-parsers   ─┐                                            │
 OTLP / 이벤트 ► │ tokencat-ingest    ─┼──► tokencat-core CentralHub ──► 스냅샷 ────┼──► app/ (Tauri v2 트레이 + 대시보드)
 OS 소켓 ──────► │ tokencat-detectors ─┤        (하나의 세션 목록)                  │    tokencatd (헤드리스)
 GitHub ───────► │ tokencat-updater   ─┘                                            │
                 └──────────────────────────────────────────────────────────────────┘
```

| 경로 | 내용 |
|---|---|
| `crates/tokencat-core` | 도메인 모델, 모든 출처를 합치는 스레드 안전 `CentralHub`, 정가 기준 비용 추정, 수집기·파서·업데이터 트레이트, 개인정보·정직한 속도 보장 |
| `crates/tokencat-ingest` | 루프백 HTTP 서버: OTLP/HTTP JSON(`gen_ai.*`), `POST /v1/events`, `/v1/health`, `/v1/snapshot`, `/v1/stream`(SSE) |
| `crates/tokencat-detectors` | OS 수준 LLM 연결 감지, 알려진 엔드포인트와 로컬 런타임 포트, 홈·WSL 경로 해석 |
| `crates/tokencat-parsers` | 파일 감시가 붙은 세션 로그 파서(Claude Code, Codex, omp, Antigravity)와 Momo 수집기 |
| `crates/tokencat-updater` | GitHub 릴리스 클라이언트, SHA-256 검증, 안전한 압축 해제와 롤백 가능한 제자리 교체, v0.x 설정 가져오기 |
| `crates/tokencat-daemon` | 수집기를 하나의 허브로 묶는 `CentralRuntime`, 설정 저장소, 헤드리스 `tokencatd` 실행 파일 |
| `app/` | Tauri v2 + React 앱: 트레이 아이콘, 플라이아웃, 대시보드(`app/src-tauri`가 `tokencat-app` 크레이트, 실행 파일 `TokenCat`). [`app/README.md`](app/README.md) 참고 |
| `app/previews/` | 데모 데이터로 렌더링한 스크린샷 |
| `Assets/` | 원본 픽셀 아트(러너 시트·머리·아이콘)와 결정적 생성기 |
| `v0.26.0` 태그 | v0.x 앱(macOS용 Swift, Windows용 .NET). v2에서 제거했고 Git 기록에 남아 있습니다 |

미리보기(`?demo=1`로 렌더링): [플라이아웃, 어두운 테마](app/previews/flyout-dark.png) · [플라이아웃, 밝은 테마](app/previews/flyout-light.png) · [대시보드, 어두운 테마](app/previews/dashboard-dark.png) · [대시보드, 밝은 테마(영어)](app/previews/dashboard-light-en.png) · [설정, 어두운 테마](app/previews/settings-dark.png) · [위젯, 어두운 테마](app/previews/widget-dark.png) · [위젯, 밝은 테마](app/previews/widget-light.png) · [고양이 스킨](app/previews/cat-skins.png)

## 개발

안정 Rust 도구 체인(1.88 이상, edition 2024)과 Node.js 24가 필요합니다. Windows는 MSVC 빌드 도구, macOS는 Xcode 명령줄 도구가 필요합니다.

```sh
# 프런트엔드 먼저: cargo가 app/dist를 실행 파일에 넣습니다.
cd app && npm ci && npm run build && cd ..

cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked

# 데스크톱 앱 (실행 파일: target/release/TokenCat 또는 TokenCat.exe)
cargo build --release -p tokencat-app --locked
target/release/TokenCat --self-test        # 격리된 허브 종단 간 검사 + 앱 설정·리소스 검사, PASS 출력 후 종료 코드 0

# 헤드리스 허브
cargo run -p tokencat-daemon --bin tokencatd -- --self-test
cargo run -p tokencat-daemon --bin tokencatd -- --daemon     # Ctrl+C까지 허브 실행
cargo run -p tokencat-daemon --bin tokencatd -- --snapshot   # 현재 스냅샷을 JSON으로 출력
```

UI 작업: `cd app && npm run dev`는 Tauri IPC가 없으면 데모 데이터로 브라우저 미리보기를 열고, `npm run tauri dev`는 Vite 개발 서버로 앱을 실행합니다. macOS에서는 `app/`에서 `npx tauri build --bundles app`으로 `TokenCat.app`을 만듭니다. `TOKENCAT_LOG=debug`로 stderr 로그를 볼 수 있습니다.

CI: [`rust.yml`](.github/workflows/rust.yml)이 `crates/`나 `app/`이 바뀔 때마다 Windows와 macOS에서 테스트, clippy, 릴리스 빌드, `--self-test`를 실행합니다.

## 릴리스

[`release.yml`](.github/workflows/release.yml)은 `main`에서 버전이 바뀌면 릴리스를 게시합니다.

1. **세 파일 모두** 같은 버전으로 바꿉니다: `Cargo.toml`(`[workspace.package] version`), `app/src-tauri/tauri.conf.json`(`version`), `app/package.json`(`cd app && npm version --no-git-tag-version <X.Y.Z>`로 `package-lock.json`도 함께 바뀝니다).
2. `Cargo.lock`을 갱신합니다(`cargo check --workspace`). 모든 빌드가 `--locked`로 실행됩니다.
3. [`CHANGELOG.md`](CHANGELOG.md)에 `## <X.Y.Z>` 항목을 추가합니다. 릴리스 노트가 됩니다.
4. `main`에 병합합니다. 워크플로는 버전이 서로 같은지, 태그가 아직 없는지, 최신 릴리스보다 새 버전인지 확인한 뒤 두 플랫폼을 빌드·검사하고(테스트, clippy, `--self-test`, `ProductVersion`, `Info.plist` 번들 ID와 버전, universal 바이너리, 코드 서명, zip 구성), 초안을 게시해 GitHub digest를 확인한 다음에야 최신 릴리스로 만듭니다.

평범한 `X.Y.Z` 버전만 게시합니다. `2.0.0-alpha.1` 같은 프리릴리스 버전은 두 빌드를 리허설로 실행하지만 릴리스하지 않습니다. v0.x 업데이터가 이를 `2.0.0`으로 읽기 때문입니다.

## 라이선스

이 저장소의 소스와 TokenCat이 만든 에셋은 [MIT 라이선스](LICENSE)로 공개합니다. TokenCat은 RunCat의 이미지나 코드를 쓰지 않으며, 어떤 AI 제공자나 에이전트의 공식 도구도 아닙니다.
