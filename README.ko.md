[English](README.md) · 한국어

<p align="center">
  <img src="docs/images/icon.png" width="128" height="128" alt="TokenPet">
</p>

<h1 align="center">TokenPet</h1>

<p align="center">
  <b>이 컴퓨터의 모든 AI 에이전트와 LLM 앱이 지금 무엇을 하는지<br>메뉴 막대·알림 영역의 픽셀 펫이 알려 줍니다.</b>
</p>

<p align="center">
  <a href="https://github.com/seuput-inc/TokenCat/releases/latest"><img alt="최신 릴리스" src="https://img.shields.io/github/v/release/seuput-inc/TokenCat?style=flat-square&label=release&color=4b55c8"></a>
  <img alt="Rust · WPF · SwiftUI" src="https://img.shields.io/badge/Rust-WPF%20%2B%20SwiftUI-3b4252?style=flat-square">
  <img alt="macOS · Windows" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows-4b55c8?style=flat-square">
  <img alt="개인정보: 로컬 데이터" src="https://img.shields.io/badge/privacy-local%20data-4b55c8?style=flat-square">
  <a href="LICENSE"><img alt="MIT 라이선스" src="https://img.shields.io/badge/license-MIT-3b4252?style=flat-square"></a>
</p>

<p align="center">
  <a href="https://github.com/seuput-inc/TokenCat/releases/latest/download/TokenCat-macOS.zip"><img alt="macOS용 내려받기" src="https://img.shields.io/badge/Download-macOS-4b55c8?style=for-the-badge"></a>
  &nbsp;
  <a href="https://github.com/seuput-inc/TokenCat/releases/latest/download/TokenCat-Windows.zip"><img alt="Windows용 내려받기" src="https://img.shields.io/badge/Download-Windows%2010%2F11-3b4252?style=for-the-badge"></a>
  <br>
  <sub>무료 오픈 소스 · <a href="#설치">설치</a> · <a href="#tokencat에서-업데이트">TokenCat에서 업데이트</a></sub>
</p>

<p align="center">
  <a href="ui/windows/previews/widget-dark.png"><img src="ui/windows/previews/widget-dark.png" width="368" alt="Windows 플로팅 미니 위젯"></a>
</p>

<p align="center">
  <a href="ui/windows/previews/flyout-dark.png"><img src="ui/windows/previews/flyout-dark.png" width="340" alt="세션 대시보드와 실측 토큰 속도"></a>
  &nbsp;
  <a href="ui/windows/previews/settings-dark.png"><img src="ui/windows/previews/settings-dark.png" width="340" alt="테마, 언어와 여섯 가지 펫"></a>
</p>

<p align="center">
  <a href="ui/windows/previews/motion-dark.png"><img src="ui/windows/previews/motion-dark.png" width="640" alt="속도와 클릭에 따른 펫 동작"></a>
  <br>
  <sub>Windows 네이티브 앱에서 예시 데이터로 렌더링한 화면입니다.</sub>
</p>

<p align="center">
  <a href="#감지하는-것">감지</a> ·
  <a href="#개인정보와-정직한-수치">개인정보</a> ·
  <a href="#설치">설치</a> ·
  <a href="#tokencat에서-업데이트">TokenCat에서 업데이트</a> ·
  <a href="#구조">구조</a> ·
  <a href="#개발">개발</a> ·
  <a href="#릴리스">릴리스</a>
</p>

---

**TokenPet v2.1.0**은 여러 AI 에이전트가 지금 어떤 일을 하는지 한곳에 보여 줍니다. Windows 알림 영역이나 macOS 메뉴 막대의 펫을 누르면 작업 중인 세션과 입력을 기다리는 세션, 토큰 사용량과 실측 속도를 확인할 수 있습니다. 여섯 마리 중 원하는 펫을 고르고 대시보드에서 눌러 보세요.

Windows의 WPF와 macOS의 SwiftUI가 같은 Rust 코어에 직접 연결됩니다. 두 앱 모두 웹뷰가 필요 없습니다. 기존 TokenCat 사용자는 앱에서 바로 [업데이트](#tokencat에서-업데이트)할 수 있습니다.

## 감지하는 것

TokenPet은 지원 앱 목록이 없어도 LLM과 통신하는 프로그램을 알아챕니다. 허브에는 네 가지 출처가 들어오며, 위에서부터 자세한 순입니다.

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

macOS 13 이상을 사용하는 Apple silicon 및 Intel Mac을 지원합니다.

1. **TokenCat-macOS.zip**을 내려받아 풀고 `TokenCat.app`을 **응용 프로그램** 폴더로 옮깁니다.
2. Apple 공증이 없는 ad-hoc 서명 앱이라 한 번 허용해야 합니다. macOS 15 이상은 앱을 연 뒤 **시스템 설정 › 개인정보 보호 및 보안 › 그래도 열기**, 이전 버전은 앱을 Control-클릭하고 **열기**를 고릅니다.

### Windows

Windows 10 및 11(x64)을 지원합니다. 단일 실행 파일에 .NET 10 런타임과 Rust 코어가 포함돼 별도 설치가 필요 없습니다.

1. **TokenCat-Windows.zip**(`TokenCat.exe`, `LICENSE`)을 `%LOCALAPPDATA%\Programs\TokenCat`에 풀고 그곳에서 `TokenCat.exe`를 실행합니다. 압축 파일 안이나 임시 폴더에서 실행하면 스스로 업데이트할 수 없습니다.
2. 코드 서명이 없는 앱이라 SmartScreen이 뜨면 **추가 정보 › 실행**을 누릅니다. Windows 11에서 스마트 앱 컨트롤이 켜져 있으면 서명하지 않은 앱은 실행되지 않습니다.
3. Windows 11은 새 트레이 아이콘을 **^** 안에 넣습니다. 펫을 작업 표시줄로 끌어 두면 계속 보입니다.

### 설정과 데이터

| | Windows | macOS |
|---|---|---|
| v2 설정 | `%LOCALAPPDATA%\TokenCat\v2-config.json` | `~/Library/Application Support/TokenCat/v2-config.json` |

설정에서 펫, 테마와 언어를 고르고 업데이트를 확인합니다. 공용 설정 파일에는 수집기, 자동 업데이트 확인, 유휴·만료 시간과 에이전트 홈 경로 설정이 들어 있습니다.

## TokenCat에서 업데이트

TokenCat v2.0.x와 v0.26.0에서 **업데이트**를 누르거나 자동 확인 알림을 따라가세요. 기존 앱이 설치된 위치에서 교체된 뒤 다시 실행됩니다. v2 설정은 그대로 사용하고, v0.x의 언어와 자동 업데이트 설정은 한 번 가져옵니다. 로컬 수집 주소도 `127.0.0.1:16493`으로 유지됩니다.

기존 업데이터가 새 앱을 인식하도록 파일 이름과 형식을 유지합니다. Windows ZIP의 최상위에는 `TokenCat.exe`와 `LICENSE`가 있습니다. Mac ZIP에는 번들 ID가 `dev.seuput.TokenCat`인 `TokenCat.app`이 있습니다. 구형 Mac용 `TokenCat.zip`은 `TokenCat-macOS.zip`과 내용이 같습니다. 각 파일은 설치 전에 SHA-256으로 검증합니다.

## 구조

```text
                 ┌──────────────── tokencat-daemon (CentralRuntime) ────────────────┐
 에이전트 로그 ► │ tokencat-parsers   ─┐                                            │
 OTLP / 이벤트 ► │ tokencat-ingest    ─┼──► tokencat-core CentralHub ──► 스냅샷 ────┼──► tokencat-ffi → WPF / SwiftUI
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
| `crates/tokencat-ffi` | 수집기 시작·종료, 스냅샷 구독, 시스템 지표, 설정과 업데이트를 제공하는 C 인터페이스 |
| [`ui/kit/`](ui/kit/) | 두 앱이 공유하는 디자인 토큰, 한영 문구와 픽셀 펫 프레임 |
| [`ui/windows/`](ui/windows/) | .NET 10 WPF 위젯과 플라이아웃, WinForms 트레이 아이콘 및 [미리보기](ui/windows/previews/) |
| [`ui/macos/`](ui/macos/) | AppKit 메뉴 막대 아이콘과 SwiftUI 팝오버 |

## 개발

저장소 루트에서 안정 버전 Rust와 Cargo로 공용 코어를 검사합니다. 헤드리스 허브만 검사하려면 세 번째 명령을 사용하세요.

```sh
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked
cargo run --locked -p tokencat-daemon --bin tokencatd -- --self-test
```

### Windows · .NET 10 SDK + Rust MSVC

```powershell
./ui/windows/package.ps1
```

스크립트는 `tokencat_ffi.dll`을 내장한 단일 실행 파일을 발행하고, 버전과 `--self-test`를 확인한 뒤 `ui/windows/dist/TokenCat-Windows.zip`을 만듭니다. [Windows 개발 안내](ui/windows/README.md)에서 미리보기 렌더링 방법을 확인하세요.

### macOS · Xcode + rustup + Python 3

```sh
./ui/macos/build-app.sh
swift test --package-path ui/macos
ui/macos/dist/TokenCat.app/Contents/MacOS/TokenCat --self-test
```

빌드 스크립트가 arm64와 x86_64용 Rust 정적 라이브러리와 Swift 실행 파일을 빌드하고 `ui/kit/*.json`을 번들에 넣은 뒤 ad-hoc 서명을 검증합니다.

## 릴리스

1. 루트 `Cargo.toml`의 `[workspace.package]` 버전을 변경합니다. Windows의 `ProductVersion`과 macOS의 `CFBundleShortVersionString`은 이 값을 사용합니다.
2. `cargo check --workspace`로 `Cargo.lock`을 갱신하고 [변경 기록](CHANGELOG.md)에 `## X.Y.Z` 항목을 작성합니다.
3. 변경 사항을 `main`에 병합합니다. [Release](.github/workflows/release.yml)가 [Rust](.github/workflows/rust.yml)의 두 네이티브 앱 빌드, 자체 검사와 패키지 검증을 실행합니다. 초안에 업로드된 파일 세 개의 SHA-256을 확인한 뒤 최신 정식 릴리스로 게시합니다.

기존 최신 버전보다 높은 `X.Y.Z`만 게시합니다. 프리릴리스는 빌드와 검사만 진행합니다.

## 라이선스

이 저장소의 소스와 TokenPet이 만든 에셋은 [MIT 라이선스](LICENSE)로 공개합니다. TokenPet은 RunCat의 이미지나 코드를 쓰지 않으며, 어떤 AI 제공자나 에이전트의 공식 도구도 아닙니다.
