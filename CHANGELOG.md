# Changelog · 변경 기록

The release workflow puts the `## <version>` entry into that version's release notes. · 릴리스 워크플로가 `## <버전>` 항목을 그 버전의 릴리스 노트에 넣습니다.

## 2.1.1

- On Windows and macOS, speed draws emerald and cyan streaks, today’s tokens sparkle in gold and amber, CPU usage sends up orange and coral embers, and RAM usage fills the air with violet and indigo bubbles. · Windows와 macOS에서 생성 속도는 초록·청록빛 속도선으로, 오늘의 토큰 수는 금빛·호박빛 별로, CPU 사용량은 주황·산호빛 불씨로, RAM 사용량은 보랏빛·남빛 거품으로 표시합니다.
- Sparks appear beside the speed in each Working session row. · 작업 중인 세션 행마다 속도 옆에서 작은 불꽃이 피어오릅니다.

## 2.1.0

**TokenPet for Windows and macOS · Windows와 macOS용 TokenPet**

- Windows now uses a native .NET 10 tray, floating widget and flyout. macOS uses a SwiftUI menu bar popover on Apple silicon and Intel. Neither app needs a WebView. · Windows는 .NET 10으로 만든 트레이, 플로팅 위젯과 플라이아웃을 제공합니다. Apple silicon과 Intel Mac에서는 SwiftUI 메뉴 막대 팝오버를 사용합니다. 두 앱 모두 웹뷰가 필요 없습니다.
- Choose from six pixel pets. Their pace reflects measured token speed and concurrent work. Click a pet to make it jump and show hearts. · 픽셀 펫 여섯 마리 중 하나를 골라 보세요. 실측 토큰 속도와 동시 작업 수에 따라 움직임이 달라지고, 클릭하면 펫이 뛰어오르며 하트가 나타납니다.
- Both apps use the same Rust core through `tokencat-ffi` for session collection, usage, system metrics and updates. They share colors, spacing, Korean and English labels, and pet frames in `ui/kit/`. · 두 앱은 `tokencat-ffi`를 통해 같은 Rust 코어에서 세션 수집, 사용량 집계, 시스템 지표 측정과 업데이트를 처리합니다. 색상, 간격, 한영 문구와 펫 프레임은 `ui/kit/`에서 공유합니다.
- TokenCat v2.0.x and v0.26.0 can update in place. The downloads, `TokenCat.exe` and `TokenCat.app` keep their existing names. · TokenCat v2.0.x와 v0.26.0에서 기존 업데이트 기능으로 설치할 수 있습니다. 다운로드 파일 이름과 `TokenCat.exe`, `TokenCat.app` 이름을 유지했습니다.

## 2.0.2

**New pixel-art cat mascot · 새 픽셀 아트 고양이 마스코트**

- The mascot is now drawn from pixel-perfect `pixelbanana` sprite sheets for all four skins (Snow, Cheese, Tuxedo, Calico) with run, walk, idle and base animations. · 마스코트를 네 가지 스킨(Snow·Cheese·Tuxedo·Calico) 모두 달리기·걷기·대기·기본 애니메이션을 담은 픽셀 단위로 정확한 `pixelbanana` 스프라이트 시트로 그립니다.
- Sprites scale by whole device pixels so they stay crisp in the tray flyout, dashboard, settings and the floating mini-widget. · 스프라이트를 정수 배율의 기기 픽셀로 키워 트레이 플라이아웃·대시보드·설정·떠 있는 미니 위젯에서 흐려지지 않습니다.

## 2.0.1

**Hotfix: stop the macOS crash and the session flood on large histories · 긴급 수정: 기록이 많을 때 macOS 크래시와 세션 폭주 해결**

- The log watcher now reads only logs changed in the last 24 hours, newest 32 files at most, and only the header line plus the last 2 MiB of files larger than 4 MiB; a file that drops out of the recent set resumes where it left off. · 로그 감시기가 최근 24시간 안에 바뀐 로그만, 최신순 최대 32개 파일만 읽고, 4 MiB를 넘는 파일은 헤더 줄과 마지막 2 MiB만 읽습니다. 최근 목록에서 빠진 파일은 돌아오면 읽던 위치부터 이어 읽습니다.
- Only active and recent sessions are listed: sessions idle for 10 minutes leave the live list and pick up their totals again if they come back (no double-counted tokens); old history no longer shows as Working, and the list keeps busy/waiting sessions plus the latest 15 (fixes the 248-session flood). · 활성·최근 세션만 보여 줍니다. 10분 동안 활동이 없으면 라이브 목록에서 내리고, 다시 나타나면 누적 사용량을 이어 받아 토큰을 중복 집계하지 않습니다. 과거 기록이 작업 중으로 보이지 않으며, 목록은 바쁜·대기 세션과 최신 15개로 제한합니다(세션 248개가 쏟아지던 문제 해결).
- OS-detected helper processes of the same executable and endpoint are merged into one row. · 같은 실행 파일·엔드포인트의 OS 감지 helper 프로세스를 한 줄로 합칩니다.
- Snapshots to the app window, tray and `/v1/stream` SSE are sent at most once every 200 ms, always with the latest state (fixes the macOS crash). · 앱 창·트레이·`/v1/stream` SSE로 가는 스냅샷을 200ms마다 최대 1회, 항상 최신 상태로 보냅니다(macOS 크래시 해결).

## 2.0.0

**TokenCat v2: rewritten in Rust with a native Tauri v2 app · TokenCat v2: Rust로 새로 쓰고 Tauri v2 네이티브 앱으로 바꿈**

- One central hub (`CentralHub`) in Rust now collects every source into a single session list with list-price cost estimates and honest speeds (measured only, never guessed). · Rust로 만든 하나의 중앙 허브(`CentralHub`)가 모든 출처를 하나의 세션 목록으로 모으고, 정가 기준 비용 추정과 실측만 쓰는 정직한 속도를 보여 줍니다.
- Universal AI detection: OTLP/HTTP GenAI telemetry (`gen_ai.*`) and `POST /v1/events` on the same loopback `127.0.0.1:16493`, an OS-level LLM connection detector for known AI endpoints and local runtimes, and session collectors for Claude Code, Codex, omp, Antigravity and Momo. · 범용 AI 감지: 같은 루프백 `127.0.0.1:16493`에서 OTLP/HTTP GenAI 실측(`gen_ai.*`)과 `POST /v1/events`를 받고, OS 수준 LLM 연결 감지기로 알려진 AI 엔드포인트와 로컬 런타임을 찾으며, Claude Code·Codex·omp·Antigravity·Momo 세션을 수집합니다.
- Redesigned tray icon, flyout and dashboard on Tauri v2 (macOS menu bar, Windows notification area) with light and dark themes and English and Korean. · Tauri v2로 트레이 아이콘·플라이아웃·대시보드를 새로 디자인했고(macOS 메뉴 막대, Windows 알림 영역), 밝은·어두운 테마와 영어·한국어를 지원합니다.
- Updating from v0.x is automatic: TokenCat 0.9.0 or later (including 0.26.0) replaces itself in place with v2 from the **Update** button or the automatic check, and the language and automatic-update settings carry over. v2 updates itself with mandatory SHA-256 verification, backup and rollback. · v0.x에서 자동으로 넘어옵니다: TokenCat 0.9.0 이상(0.26.0 포함)은 **업데이트** 버튼이나 자동 확인으로 같은 자리에서 v2로 교체되며 언어와 자동 업데이트 설정이 이어집니다. v2는 SHA-256 검증·백업·롤백을 거쳐 스스로 업데이트합니다.
- The v0.x Swift and .NET apps are removed from the repository; they remain in Git history at the `v0.26.0` tag. · v0.x Swift·.NET 앱은 저장소에서 제거했으며 `v0.26.0` 태그의 Git 기록에 남아 있습니다.

## 0.26.0

**macOS and Windows**

- GUI launches now resolve allowlisted path and config environment variables (shell files and login shell on macOS; live User and Machine registry on Windows) without restarting, and support `TOKENCAT_EXTRA_HOMES` and comma-separated `CODEX_HOME`. · GUI 실행 시에도 허용 목록에 있는 경로·설정 환경변수(macOS는 셸 파일과 로그인 셸, Windows는 사용자·시스템 레지스트리)를 재시작 없이 반영하며, `TOKENCAT_EXTRA_HOMES`와 쉼표로 구분된 `CODEX_HOME`을 지원합니다.
- Watched roots, client profiles (omp), VS Code editors, custom `HERMES_HOME`, and `<APP>_DB` overrides refresh dynamically; `LogWatcher` automatically restarts when watched folders are added, replaced, or error out. · 감시 루트, 클라이언트 프로필(omp), VS Code 계열 편집기, 사용자 지정 `HERMES_HOME`, `<APP>_DB` 경로가 동적으로 갱신되며, 감시 폴더가 추가·교체되거나 오류가 나면 `LogWatcher`가 자동으로 다시 시작됩니다.
- Subagent folders containing dots (`.`) in Claude Code, Gemini CLI, and Qwen Code are now discovered properly. · Claude Code, Gemini CLI, Qwen Code에서 점(`.`)이 들어간 하위 에이전트 폴더도 정상적으로 탐색합니다.
- Telemetry setup and disconnect now follow `CODEX_HOME`, `CLAUDE_CONFIG_DIR`, `GEMINI_CLI_HOME`, and `QWEN_HOME`/`QWEN_RUNTIME_DIR`, restoring recorded paths even after those variables are unset. · 실측 설정과 연결 해제가 `CODEX_HOME`, `CLAUDE_CONFIG_DIR`, `GEMINI_CLI_HOME`, `QWEN_HOME`/`QWEN_RUNTIME_DIR`을 따르며, 환경변수가 해제된 뒤에도 기록된 경로를 복원합니다.

**Windows**

- Running WSL distributions (`\\wsl.localhost\<distro>\home\*`) are now tracked automatically without waking stopped distributions, with `wsl -d <distro> --cd …` resume commands and File Explorer path mapping. · 중지된 배포판을 깨우지 않고 실행 중인 WSL 배포판(`\\wsl.localhost\<distro>\home\*`)을 자동으로 추적하며, `wsl -d <distro> --cd …` 이어하기 명령과 파일 탐색기 경로 매핑을 지원합니다.
- Case-insensitive path tracking and true NTFS file identity (`GetFileInformationByHandle`) prevent duplicate entries and missed log replacements during NTFS creation-time tunneling. · 대소문자를 구분하지 않는 경로 추적과 실제 NTFS 파일 식별(`GetFileInformationByHandle`)로 중복 항목과 NTFS 생성 시각 터널링 중 로그 교체 누락을 방지합니다.

## 0.25.2

**macOS and Windows**

- The `Live usage limits` setting now says what it does: OpenAI is asked through the Codex CLI's sign-in, and Anthropic through sign-ins saved by Claude Code, omp or Pi. On Windows, a live Claude limit's help names those sign-ins too. · `실시간 한도 확인` 설명이 실제 동작대로 OpenAI는 Codex CLI, Anthropic은 Claude Code·omp·Pi에 저장된 로그인으로 묻는다고 알립니다. Windows에서는 실시간 Claude 한도의 도움말도 그 로그인들을 말합니다.

**macOS**

- After a relaunch, a saved Claude limit from an earlier live check is shown as a record with its age, not as `Live` with live-check help. · 재시작 뒤 이전 실시간 확인으로 저장된 Claude 한도를 `실시간`과 실시간 확인 도움말 대신, 기록 시점이 붙은 기록으로 보입니다.

## 0.25.1

**macOS and Windows**

- A session's inline details name the account its usage limits count against (`Account  dev@example.com · Team`), as the limits card names it. · 세션 인라인 상세에 그 세션의 사용 한도가 집계되는 계정을 사용 한도 카드와 같은 이름으로 보입니다(`계정  dev@example.com · Team`).
- Measurement rows under the `Request measurement` caption are named by client and short ID, such as `Claude Code · 4d044f6d`, instead of repeating the caption on every row. · `요청 실측` 캡션 아래의 실측 행이 캡션을 행마다 되풀이하지 않고 `Claude Code · 4d044f6d`처럼 클라이언트와 짧은 ID로 이름을 보입니다.
- omp's internal agents are shown without their leading underscores (`advisor`, not `__advisor`). · omp 내부 에이전트를 앞 밑줄 없이 보입니다(`__advisor` 대신 `advisor`).

**macOS**

- The first read of the logs after launch takes about a third less CPU (1.35 s → 0.91 s on a home with 134 sessions). · 실행 직후 첫 기록 읽기의 CPU 시간이 약 3분의 1 줄었습니다(세션 134개 기준 1.35초 → 0.91초).

## 0.24.3

**macOS and Windows**

- An omp or Pi session whose log has no credential pin, such as a subagent running Codex, is attributed to the account that actually answered: each reply's credential id is matched with the account in omp's credential store, so the usage-limit card shows that account instead of the Codex CLI's stale login. · 자격 증명 핀이 없는 omp·Pi 세션(예: Codex를 쓰는 하위 에이전트)을 실제로 응답한 계정에 귀속합니다. 각 응답의 자격 증명 ID를 omp 자격 증명 저장소의 계정과 맞춰, 사용량 한도 카드가 Codex CLI의 오래된 로그인 대신 그 계정을 보여 줍니다.

## 0.24.2

**macOS and Windows**

- A session row without its own title no longer repeats its project caption: it is named by its client and short ID, such as `Claude Code · a1b2c3d4`, and doesn't name the client a second time. · 자체 제목이 없는 세션 행이 프로젝트 캡션을 다시 적지 않고 `Claude Code · a1b2c3d4`처럼 클라이언트와 짧은 ID로 이름을 보이며, 클라이언트 이름을 두 번 적지 않습니다.
- Showing earlier records puts them under their project's caption after its recent sessions, so a project's caption appears only once. · 이전 기록을 펼치면 그 기록이 프로젝트 캡션 아래 최근 세션 뒤에 붙어, 프로젝트 캡션이 한 번만 보입니다.

## 0.24.1

**macOS**

- Built per architecture in parallel with per-file optimization; the app behaves the same, and no slowdown appeared in paired benchmarks. Developer builds are much faster (a one-file change about 7–20 s instead of about 5 minutes). · 아키텍처별 병렬·파일 단위 최적화로 빌드합니다. 앱 동작은 같고 비교 측정에서 느려지지 않았습니다. 개발 빌드가 크게 빨라졌습니다(파일 하나 수정 시 약 5분 → 7~20초).

## 0.24.0

**macOS and Windows**

- The session list groups sessions under a small caption for each project, the project with the most urgent session first; rows no longer repeat the folder before their title, and the expanded list keeps folding older records behind one row instead of showing date captions. · 세션 목록이 프로젝트마다 작은 캡션 아래에 세션을 묶고 가장 급한 세션이 있는 프로젝트를 먼저 보입니다. 행 제목 앞의 폴더 이름은 더 이상 반복하지 않으며, 펼친 목록은 날짜 캡션 대신 오래된 기록을 한 줄 뒤로 접어 둡니다.

## 0.23.0

**macOS and Windows**

- A session titled by its client now shows its project folder first, in gray, as in `TokenCat › Settings cleanup`; a long folder keeps both ends. The folder no longer repeats on the second line. · 클라이언트가 붙인 제목이 있는 세션은 `TokenCat › Settings cleanup`처럼 프로젝트 폴더를 제목 앞에 회색으로 보여 주며, 긴 폴더 이름은 앞뒤를 남기고 줄입니다. 둘째 줄에서는 폴더를 다시 적지 않습니다.
- Windows: Narrator reads the widget's running subagent count. · Windows: 내레이터가 위젯의 실행 중인 하위 에이전트 수를 읽습니다.

## 0.22.0

**macOS and Windows**

- The AI menu bar item (and Windows widget) now shows running subagents beside the session count as a small `↳3`, up to 99. The item widens only while subagents run; the session count still counts each session once. · AI 메뉴 막대 항목(Windows 위젯 포함)이 세션 수 옆에 실행 중인 하위 에이전트 수를 작은 `↳3`으로 보여 줍니다(최대 99). 하위 에이전트가 실행 중일 때만 항목이 넓어지며, 세션 수는 여전히 세션마다 한 번만 셉니다.

## 0.21.0

**macOS and Windows**

- About half the work per warm sample, faster first data and lower memory in paired macOS benchmarks: first data arrived about 2.5 times faster on a busy home folder, and memory footprint fell from about 53 MB to 40 MB. Both platforms reduce repeated collection and rendering work; results depend on your logs and machine. · 같은 조건의 macOS 비교에서 예열 후 샘플 작업이 약 절반이 되고 첫 데이터가 빨라지며 메모리를 덜 씁니다. 로그가 많은 홈의 첫 데이터는 약 2.5배 빨라졌고 메모리 사용은 약 53MB에서 40MB로 줄었습니다. 두 플랫폼 모두 반복 수집·그리기 작업을 줄였으며 로그·기기에 따라 결과는 달라집니다.
- Clearer client names, usage-limit provenance and unmeasured-speed text, with less repeated log-wait information. Session details and system metrics are easier to operate with the keyboard and assistive technology. · 클라이언트 이름·한도 출처·속도 미실측 안내를 또렷하게 하고 로그 대기 안내 중복을 줄였습니다. 세션 상세·시스템 지표를 키보드와 보조 기술로 더 쉽게 다룹니다.
- About says which sign-in each usage-limit check uses: OpenAI through the Codex CLI's, Anthropic through Claude Code's, omp's or Pi's. Update traffic is listed separately. Telemetry diagnostics replace unknown service, metric and unit names with a fixed marker instead of echoing them. · 정보 탭이 한도 확인에 쓰는 로그인을 구분해 적습니다. OpenAI는 Codex CLI의 로그인, Anthropic은 Claude Code·omp·Pi의 로그인을 쓰고, 업데이트 접속은 따로 적습니다. 실측 진단은 모르는 서비스·지표·단위 이름을 그대로 보이지 않고 고정 표시로 바꿉니다.
- A snapshot file that stays broken is parsed once until it changes, instead of every sample; unreadable files are still retried. Turning Live usage limits back on checks promptly instead of waiting up to 10 minutes, and an account switch is dated by its config write, so sessions started right after a switch get the new account. · 계속 깨진 스냅숏 파일은 매 샘플이 아니라 바뀔 때까지 한 번만 해석하며, 읽을 수 없던 파일은 계속 다시 시도합니다. 실시간 한도 확인을 다시 켜면 최대 10분을 기다리지 않고 바로 확인합니다. 계정 전환 시각은 설정 파일이 기록된 시각으로 잡아, 전환 직후 시작한 세션도 새 계정에 붙습니다.

**macOS**

- Logs are checked every second while sessions are live or the dashboard is open, and every 5 seconds otherwise; log writes still update immediately. · 진행 중인 세션이 있거나 상세 화면이 열려 있으면 1초마다, 그 밖에는 5초마다 로그를 확인하며 로그 기록은 여전히 즉시 반영합니다.
- The menu bar no longer redraws when only its help text changes, and reuses its text layout; the Settings window stays within 600 pt and the longer Menu Bar pane scrolls. · 도움말만 바뀔 때는 메뉴 막대를 다시 그리지 않고 글자 배치를 재사용합니다. 설정 창은 600pt 안에 머물고, 긴 메뉴 막대 탭은 스크롤됩니다.
- Settings secondary text has stronger contrast and follows Increase Contrast while the window is open; VoiceOver can no longer reorder items that Minimal disables. Notifications hand the system only random per-run identifiers, never log paths or session IDs; notifications left by older versions with such identifiers are removed, and input-needed notifications for sessions still waiting are restored after a relaunch. · 설정 보조 글자의 대비를 높였고 창이 열린 채 '대비 증가'를 바꿔도 따라갑니다. 최소 표시에서 꺼진 항목은 VoiceOver로도 순서를 바꿀 수 없습니다. 알림은 시스템에 실행마다 새로 만든 임의 식별자만 넘기며 로그 경로나 세션 ID는 넘기지 않습니다. 그런 식별자를 담은 이전 버전 알림은 지우고, 다시 실행하면 아직 입력을 기다리는 세션의 알림을 되살립니다.
- Turning off Live usage limits also discards checks already running without displaying or saving their results. omp limits recorded in profile, PI_CONFIG_DIR and XDG agent folders now appear too. · 실시간 한도 확인을 끄면 이미 진행 중인 결과도 표시·저장하지 않습니다. 프로필·PI_CONFIG_DIR·XDG 에이전트 폴더에 기록된 omp 한도도 보입니다.
- Snapshot files caught mid-write are retried on the next sample; long log lines and inactive sessions no longer retain unnecessary buffers and cached metadata. Malformed omp window lengths no longer crash the app. · 기록 중 읽힌 스냅숏 파일은 다음 샘플에서 다시 읽으며 긴 로그 줄·비활성 세션이 불필요한 버퍼·메타데이터를 계속 보관하지 않습니다. 잘못된 omp 창 길이로 앱이 종료되지 않습니다.
- When macOS drops or coalesces file events, TokenCat rediscovers logs right away instead of waiting for the next minute's discovery. · macOS가 파일 이벤트를 버리거나 합치면 다음 1분 탐색을 기다리지 않고 바로 로그를 다시 찾습니다.

**Windows**

- Supported Windows 11 surfaces use acrylic and Mica, with solid fallbacks, proper High Contrast colors and clearer focus/selection outlines. The desktop widget stays distinct on light and dark wallpapers. · 지원되는 Windows 11 화면에 acrylic·Mica를 쓰고 단색 대체·고대비 색·포커스 및 선택 테두리를 개선했습니다. 위젯은 밝고 어두운 배경화면에서도 구별됩니다.
- Settings and tray animation reuse unchanged rendering resources, and the tray icon no longer disappears and reappears when its frames are refreshed. First-launch tray guidance is in the welcome card, without an unsolicited notification, and the flyout opens by itself only on the first launch. · 설정·트레이 애니메이션이 바뀌지 않은 렌더링 자원을 재사용하며, 프레임을 새로 고칠 때 트레이 아이콘이 사라졌다 다시 나타나지 않습니다. 첫 실행 트레이 안내는 원치 않는 알림 대신 시작 안내 카드에 있고, 플라이아웃은 첫 실행에만 저절로 열립니다.
- In High Contrast, small buttons have outlines and hover/press use system highlight colors; Narrator hears when a session row expands or collapses. · 고대비에서는 작은 버튼에 테두리가 생기고 호버·누름에 시스템 강조색을 씁니다. 세션 행이 펼쳐지거나 접히면 내레이터가 알려 줍니다.
- Gemini CLI and Qwen Code timestamps follow the shared parser: millisecond precision with a time zone required. Large token totals saturate instead of wrapping or failing, and watcher overflow requests a real rediscovery. · Gemini CLI·Qwen Code 시각도 공통 해석기를 따라 밀리초 단위·시간대 필수로 읽습니다. 큰 토큰 합계는 넘치거나 실패하지 않고 최댓값에 머물며 파일 감시 넘침은 실제 재탐색을 요청합니다.

## 0.20.0

**macOS and Windows**

- New opt-in **Weekly limit** menu bar/widget item shows the least weekly percentage left among shown accounts, with that provider's icon, low-limit colors and account/reset details in help. Defaults and presets leave it off. · 새 **주간 한도** 메뉴 막대·위젯 항목을 켜면 표시 중인 계정 가운데 가장 적게 남은 주간 잔여율을 제공사 아이콘과 함께 보여 주고, 잔여량이 적으면 색으로 알리며 도움말에 계정·초기화 정보를 담습니다. 기본 항목과 프리셋에서는 꺼져 있습니다.
- An account's usage limits say **Live** only when every displayed window is a fresh live check; otherwise provenance shows the oldest non-live window's recorder and age, so a fresh window no longer hides an older record. · 계정의 사용 한도는 표시된 모든 창이 최근 실시간 확인 값일 때만 **실시간**으로 보입니다. 그렇지 않으면 실시간이 아닌 창 가운데 가장 오래된 창의 기록자와 나이를 보여 주어 최근 창이 오래된 기록을 가리지 않습니다.

## 0.19.1

**macOS and Windows**

- Usage limits now group each account's provider, name and provenance on the left, with aligned window meters, percentages and reset countdowns on the right, 5-hour before weekly. Provider names and provenance are no longer repeated per window, and account names are shortened without hiding distinctions. · 사용 한도는 계정마다 왼쪽에 제공사·이름·출처를 모으고, 오른쪽에 창별 막대·사용률·초기화까지 남은 시간을 정렬하며 5시간을 주간보다 먼저 둡니다. 창마다 제공사와 출처를 되풀이하지 않고, 계정 이름은 구별을 유지하며 줄여 보입니다.

## 0.19.0

**macOS and Windows**

- Usage limits now stay separate for every subscription account in use. Running sessions pick the accounts shown; otherwise the card uses the most recently active account, then the client's default. When multiple accounts are known, e-mail labels distinguish them. · 사용 중인 구독 계정마다 한도를 따로 보여 줍니다. 진행 중인 세션의 계정을 우선하고, 없으면 가장 최근 활동 계정, 클라이언트 기본 계정 순으로 고릅니다. 알려진 계정이 여럿이면 이메일로 구별합니다.
- Claude live checks use each account's own Claude Code, omp or Pi sign-in, and omp/Pi records cover all accounts. Codex live checks stay with the Codex CLI account; other accounts use their recorded limits. Account IDs and e-mails stay in memory, and saved Claude limits use one-way hashed keys. · Claude 실시간 확인은 계정마다 그 계정의 Claude Code·omp·Pi 로그인을 쓰고, omp·Pi 기록도 모든 계정을 다룹니다. Codex 실시간 확인은 Codex CLI 계정에만 적용하며 다른 계정은 기록된 한도를 씁니다. 계정 ID·이메일은 메모리에만 두고 저장하는 Claude 한도는 단방향 해시 키를 씁니다.

## 0.18.2

**macOS and Windows**

- The Mac download is now `TokenCat-macOS.zip`, next to `TokenCat-Windows.zip`. The same file is also attached as `TokenCat.zip` for a while so TokenCat 0.18.1 and earlier still update in the app; from this version the app takes `TokenCat-macOS.zip`. · Mac용 내려받기 파일 이름이 `TokenCat-Windows.zip`과 짝을 맞춰 `TokenCat-macOS.zip`이 되었습니다. TokenCat 0.18.1 이하도 앱 안에서 업데이트할 수 있도록 한동안 같은 파일을 `TokenCat.zip`으로도 함께 올리며, 이번 버전부터 앱은 `TokenCat-macOS.zip`을 받습니다.
- The Windows version is no longer labelled a preview in the README, details and release notes. · README·자세한 동작·릴리스 노트에서 Windows 버전의 미리보기 표기를 뺐습니다.

## 0.18.1

**macOS and Windows**

- Claude's weekly and 5-hour limits stay live while you work through omp or Pi, even when Claude Code's own sign-in has expired: the live check now falls back to omp's or Pi's saved Claude sign-in for the same account instead of showing an older omp record. · omp·Pi로 작업하는 동안 Claude Code 자체 로그인이 만료됐어도 Claude 주간·5시간 한도가 실시간으로 유지됩니다. 실시간 확인이 오래된 omp 기록을 보이는 대신 같은 계정으로 omp·Pi에 저장된 Claude 로그인을 씁니다.

## 0.18.0

**macOS and Windows**

- New clients: Cursor (IDE agent and `cursor-agent` CLI; state, model, title, context and project, but no tokens or speed, which Cursor doesn't store), Grok Build, Hermes Agent, OpenClaw, Goose and Kimi Code (with Kimi Work and the archived kimi-cli as Kimi CLI). Grok, Hermes, Goose and Kimi Code show a measured request tok/s from the times they record; OpenClaw shows none. · 새 클라이언트: Cursor(IDE 에이전트와 `cursor-agent` CLI. 상태·모델·제목·컨텍스트·프로젝트를 보이며, Cursor가 저장하지 않는 토큰과 속도는 없음), Grok Build, Hermes Agent, OpenClaw, Goose, Kimi Code(Kimi Work, 그리고 Kimi CLI로 보이는 보관된 kimi-cli 포함). Grok·Hermes·Goose·Kimi Code는 스스로 기록한 시간으로 잰 요청 tok/s를 보이고, OpenClaw는 속도가 없습니다.
- Products that write another client's format show under their own names: Kilo Code and MiMo Code (OpenCode's store), OpenClaude and Qoder (Claude Code's), TRAE CLI (Codex's), Zoo Code and IBM Bob (Cline's). These rows show no Codex or Claude usage limits and no resume command. · 다른 클라이언트의 형식으로 기록하는 제품이 자기 이름으로 보입니다: Kilo Code·MiMo Code(OpenCode 저장소), OpenClaude·Qoder(Claude Code), TRAE CLI(Codex), Zoo Code·IBM Bob(Cline). 이 행에는 Codex·Claude 사용 한도와 재개 명령이 없습니다.
- OpenCode 2's `session_message` store is read beside the classic one; a session present in both is counted once. · OpenCode 2의 `session_message` 저장소도 기존 저장소와 함께 읽고, 양쪽에 있는 세션은 한 번만 셉니다.
- Existing clients are found in more data folders: `CODEX_HOME`, `CLAUDE_CONFIG_DIR` (also a comma-separated list) and `~/.config/claude`, Gemini CLI's sandbox folder (macOS), Cline's shared `~/.cline/data` and `CLINE_DIR`/`CLINE_DATA_DIR`/`CLINE_SESSION_DATA_DIR`, Cline-family tasks in every VS Code-style editor, omp profiles, `PI_CONFIG_DIR` and `$XDG_DATA_HOME/omp` (macOS), Pi's `PI_CODING_AGENT_SESSION_DIR` and Droid's `FACTORY_HOME_OVERRIDE`. Claude Code's `.orphaned-*` transcripts are ignored. · 기존 클라이언트를 더 많은 데이터 폴더에서 찾습니다: `CODEX_HOME`, `CLAUDE_CONFIG_DIR`(쉼표로 여럿 가능)와 `~/.config/claude`, Gemini CLI의 샌드박스 폴더(macOS), Cline 공용 `~/.cline/data`와 `CLINE_DIR`·`CLINE_DATA_DIR`·`CLINE_SESSION_DATA_DIR`, 모든 VS Code 계열 에디터의 Cline 계열 작업, omp 프로필·`PI_CONFIG_DIR`·`$XDG_DATA_HOME/omp`(macOS), Pi의 `PI_CODING_AGENT_SESSION_DIR`, Droid의 `FACTORY_HOME_OVERRIDE`. Claude Code의 `.orphaned-*` 기록은 무시합니다.
- Copy Resume Command works for the new clients that have one: `grok --resume`, `hermes --resume`, `kimi -r` and `goose session --resume --session-id`. · 재개 명령 복사가 명령이 있는 새 클라이언트에도 됩니다: `grok --resume`, `hermes --resume`, `kimi -r`, `goose session --resume --session-id`.

## 0.17.0

**macOS and Windows**

- Session titles line up: every live row puts its state glyph in the glyph column and its title on the text column shared with quiet rows and subagents, and the state's words (`Waiting for plan approval`, `Running command`, …) open the second line in place of the colored chip. · 세션 제목이 한 줄로 맞춰집니다. 진행 행마다 상태 글리프를 글리프 열에, 제목을 쉬는 행·하위 에이전트와 같은 글자 열에 두고, 색 칩 대신 상태를 말로(`계획 승인 대기`, `명령 실행 중` …) 둘째 줄 앞에 적습니다.
- Usage limits have their own card right under the header, named provider first (`Claude · 5-hour 42% used`), and an account's other live window gets its own line instead of hiding in help (Claude's weekly beside its 5-hour, and Codex's when both are logged). · 사용 한도가 헤더 바로 아래 자기 카드로 옮겨 제공사를 앞에 두고(`Claude · 5시간 42% 사용`), 계정의 다른 창도 도움말에 숨지 않고 한 줄을 따로 받습니다(Claude의 5시간 옆 주간, 둘 다 기록되면 Codex도).
- The output card is about half as tall: the total sits on the title line with the per-client split, the last record and Speed now share one line, and the bars are shorter (their scale moved to help). The session list grows to 312 pt before it scrolls, and the footer hides while everything is live (the check interval and last telemetry moved to the header's help), so a fifth live session fits without a taller popover. · 출력 카드 높이가 절반쯤으로 줄었습니다. 합계를 클라이언트별 내역과 함께 제목 줄에 두고, 마지막 기록과 지금 속도를 한 줄에 놓았으며, 막대를 낮췄습니다(눈금은 도움말로). 세션 목록은 312pt까지 늘어난 뒤 스크롤하고, 모두 정상일 때는 아래쪽 줄을 숨겨(확인 주기·마지막 실측 수신은 헤더 도움말로) 팝오버를 키우지 않고도 다섯째 진행 세션이 들어갑니다.
- One input wait is said once: a row waiting for you ends with only the time waited (`0:40`), and the output card no longer repeats `Waiting for input · reply to resume` under the header that already says it. · 입력 대기를 한 번만 말합니다. 입력을 기다리는 행은 기다린 시간(`0:40`)만 끝에 두고, 출력 카드도 헤더가 이미 말한 `입력 대기 · 답변하면 계속 기록`을 되풀이하지 않습니다.
- Speed now without a measurement says `No measured speed` instead of a `—` that read as a divider, and folded clients read `+1 more` (`외 1`) instead of a bare `+1`. · 실측이 없을 때 지금 속도는 구분선처럼 보이던 `—` 대신 `속도 실측 없음`이라고 적고, 접힌 클라이언트는 숫자만인 `+1` 대신 `외 1`(`+1 more`)로 적습니다.
- The list has one disclosure control, at its end (`Show all 12 sessions ⌄`, `Show less ⌃`), instead of a header toggle; the `+3 subagents waiting for log ⌄` line gets a chevron and turns primary on hover so it reads as a button. · 목록을 펼치고 접는 곳이 헤더 대신 목록 끝 한 곳(`세션 12개 모두 보기 ⌄`, `접기 ⌃`)이 되었고, `+3 하위 로그 대기 ⌄` 줄은 갈매기표와 마우스를 올리면 진해지는 글자로 버튼처럼 보입니다.
- The inline detail has `Copy Resume Command` and `Show in Finder` (Windows: `Show in File Explorer`) buttons, and ⌘⇧C (Ctrl+Shift+C) copies the selected session's resume command. · 인라인 상세에 `재개 명령 복사`·`Finder에서 보기`(Windows는 `탐색기에서 보기`) 버튼이 생겼고, ⌘⇧C(Ctrl+Shift+C)로 선택한 세션의 재개 명령을 복사합니다.
- A subagent without a distinguishing role reads `Subagent · a2222222` instead of a bare ID. · 구별되는 역할이 없는 하위 에이전트는 ID만 보이지 않고 `하위 에이전트 · a2222222`로 보입니다.
- The system meters share one length, and CPU's 30-second peak tick shows only when it's 5 points or more above the current value. · 시스템 미터가 같은 길이가 되었고, CPU의 30초 최고값 눈금은 지금 값보다 5 이상 높을 때만 보입니다.
- The first-launch card is one line per point with the explanations in help; a telemetry problem keeps its reason and `Open settings` on the card. · 처음 실행 카드가 항목마다 한 줄이 되고 설명은 도움말로 옮겼습니다. 실측 연결에 문제가 있으면 그 이유와 `설정 열기`는 카드에 남습니다.
- While any session waits for input, the menu bar (Windows: widget) AI number counts only those sessions. · 입력을 기다리는 세션이 있으면 메뉴 막대(Windows: 위젯) AI 숫자는 그 세션 수만 셉니다.
- Average speed shows up to three client icons whole, side by side and 1 pt apart instead of overlapping (the One Line item is a little wider). · 평균 속도의 클라이언트 아이콘을 겹치지 않고 최대 세 개까지 1pt 간격으로 나란히 그립니다(한 줄 표시의 항목이 조금 넓어짐).
- The right-click quick menu adds `N more sessions…` when more than three are live. · 진행 중인 세션이 세 개를 넘으면 우클릭 빠른 메뉴에 `그 외 N개 세션…`이 생깁니다.
- Settings › Telemetry: `Disconnect…` (with confirmation) and `Reconnect` replace the terminal command in the footer. · 설정 › 실측: 꼬리말의 터미널 명령 대신 `연결 해제…`(확인 후)와 `다시 연결` 단추를 둡니다.
- Settings › Telemetry: a working collector reads `On · 127.0.0.1:16493` with a check, idle clients `Nothing received yet`, the retry line no longer crowds the collector row, and each client row has a folder button for its config file. · 설정 › 실측: 정상 수집기는 체크와 `켜짐 · 127.0.0.1:16493`, 받은 것이 없는 클라이언트는 `아직 받은 실측 없음`으로 보이고, 재시도 줄이 수집기 줄을 밀지 않으며, 클라이언트 줄마다 설정 파일 폴더 단추가 있습니다.
- The character's visibility moved to the top of the item list (Menu Bar / Widget tab), and the item rows dim while Minimal is selected. · 캐릭터 표시를 항목 목록 맨 위(메뉴 막대·위젯 탭)로 옮기고, 최소 표시에서는 항목 줄을 흐리게 합니다.
- `Restore Defaults…` sits in its own section at the bottom of General; a found update shows only a prominent `Update` button; About lists the privacy facts as three left-aligned lines. · `기본값으로 되돌리기…`를 일반 탭 맨 아래 따로 두고, 새 버전이 있으면 강조한 `업데이트` 단추만 보이며, 정보 탭의 개인정보 문구를 왼쪽 정렬 세 줄로 나눕니다.

## 0.16.0

**macOS and Windows**

- Claude and Codex usage limits keep updating while you work through omp or Pi: TokenCat now reads, read-only, the newest 5-hour, weekly and Codex windows those clients record from their own usage checks (`usage_history` in `~/.omp/agent/agent.db` or `~/.pi/agent/agent.db`), only the percentages and times. They count as records with omp's or Pi's record time, merge with the other sources by recency, and the row says who recorded them (`… · omp recorded 4m ago`); Anthropic rows from an account other than Claude Code's are ignored. · omp나 Pi로 작업해도 Claude·Codex 사용 한도가 계속 갱신됩니다. 두 클라이언트가 직접 확인해 남기는 최근 5시간·주간·Codex 창(`~/.omp/agent/agent.db`·`~/.pi/agent/agent.db`의 `usage_history`)을 사용률과 시각만 읽기 전용으로 읽습니다. omp·Pi의 기록 시각을 가진 기록으로 다른 경로와 시각순으로 합치고, 누가 기록했는지 줄에 함께 적습니다(`… · omp 4분 전 기록`). Claude Code와 다른 계정의 Anthropic 기록은 쓰지 않습니다.
- Live usage limits are checked every minute while any running session uses that account's models, not only that provider's own client: an omp session on a Claude model keeps Claude's check at one minute, one on a GPT model keeps Codex's. · 실시간 한도 확인이 그 제공사 클라이언트뿐 아니라 그 계정의 모델을 쓰는 실행 중인 세션이 있으면 1분마다 확인합니다. Claude 모델을 쓰는 omp 세션은 Claude를, GPT 모델을 쓰는 세션은 Codex를 1분 주기로 유지합니다.
- Session rows show the session's title instead of only its project folder, and follow it live as the client renames or regenerates it: Claude Code `/rename` and generated titles, Codex thread names, OpenCode, omp and Pi, Gemini CLI, Qwen Code, Copilot CLI, Amp and Droid titles. The project stays on the row (the second line of a live row, beside the title on a quiet one), help, VoiceOver and `Speed now` name the title too, and long titles end in `…`. Only titles the client generated or you set are read, cut to one line of 80 characters and kept in memory only; Cline, Roo Code and Kilo Code (whose task title is the first prompt) keep showing the project. · 세션 행이 프로젝트 폴더 대신 세션 제목을 보여 주고, 클라이언트가 이름을 바꾸거나 다시 만들면 바로 따라갑니다. Claude Code `/rename`·자동 제목, Codex 스레드 이름, OpenCode, omp·Pi, Gemini CLI, Qwen Code, Copilot CLI, Amp, Droid 제목을 읽습니다. 프로젝트는 행에 남고(진행 중 행은 둘째 줄, 조용한 행은 제목 옆), 도움말·VoiceOver·`지금 속도`도 제목을 말하며, 긴 제목은 `…`로 줄입니다. 클라이언트가 만들었거나 사용자가 정한 제목만 한 줄 80자로 잘라 메모리에만 둡니다. 작업 제목이 첫 프롬프트인 Cline·Roo Code·Kilo Code는 그대로 프로젝트를 보여 줍니다.

## 0.15.0

**macOS and Windows**

- Gemini CLI and Qwen Code now get a measured speed (**request tok/s**). When `~/.gemini` or `~/.qwen` exists, TokenCat connects their built-in telemetry to its local collector like Codex and Claude Code: it sets `telemetry` in their `settings.json` (`enabled`, `target: "local"`, `otlpEndpoint: "http://127.0.0.1:16493"`, `otlpProtocol: "http"`, `logPrompts: false`), keeps every other key, backs up the original first, and `--disconnect-telemetry` reverts it. Each main-conversation `api_response` gives output tokens (plus thinking tokens counted apart) over its request time, attached to that session's row; subagent and utility requests are skipped. · Gemini CLI와 Qwen Code에도 실측 속도(**요청 tok/s**)가 붙습니다. `~/.gemini`나 `~/.qwen`이 있으면 Codex·Claude Code처럼 내장 실측을 로컬 수집기에 연결합니다. `settings.json`의 `telemetry`(`enabled`, `target: "local"`, `otlpEndpoint: "http://127.0.0.1:16493"`, `otlpProtocol: "http"`, `logPrompts: false`)를 설정하고 다른 키는 그대로 두며, 원본을 먼저 백업하고 `--disconnect-telemetry`로 되돌립니다. 메인 대화의 `api_response`마다 출력 토큰(따로 센 생각 토큰 포함)을 요청 시간으로 나눠 그 세션 행에 붙이고, 하위 에이전트·보조 요청은 건너뜁니다.
- A Gemini CLI or Qwen Code `settings.json` that already sends telemetry elsewhere, or isn't plain JSON, is left as it is and only that client is skipped; Settings › Telemetry shows `Not connected · existing telemetry settings kept` with the reason, and Codex and Claude Code still connect. A client installed after the connection joins it on the next launch under the same backups. · 이미 다른 곳으로 실측을 보내거나 순수 JSON이 아닌 Gemini CLI·Qwen Code `settings.json`은 그대로 두고 그 클라이언트만 건너뜁니다. 설정 › 실측에 `연결 안 함 · 기존 실측 설정 유지`와 이유가 보이며 Codex·Claude Code는 그대로 연결합니다. 연결 뒤 설치한 클라이언트는 다음 실행 때 같은 백업 아래 연결에 더해집니다.
- The collector now accepts chunked request bodies (`Transfer-Encoding: chunked`), which the Node OTLP/HTTP exporters in Gemini CLI and Qwen Code send without a length; a request with both a length and chunking, another coding or broken framing is still refused. · 수집기가 길이 없이 청크로 나눠 보내는 요청 본문(`Transfer-Encoding: chunked`)을 받습니다. Gemini CLI·Qwen Code의 Node OTLP/HTTP 전송기가 이렇게 보냅니다. 길이와 청크를 함께 쓰거나 다른 인코딩, 깨진 청크는 계속 거부합니다.
- Settings › Telemetry lists Gemini CLI and Qwen Code once detected, with buttons to show their settings files; the first-launch card names every client it connected. · 설정 › 실측에 감지된 Gemini CLI·Qwen Code 줄과 설정 파일 보기 버튼이 생기고, 처음 실행 카드는 연결한 클라이언트를 모두 적습니다.

## 0.14.2

**macOS and Windows**

- With no log folders, the empty dashboard no longer lists every client and about 30 folders: the title names no client (`Couldn't find any coding agent log folders`), one line names the supported clients, and the folders searched are in its help. · 기록 폴더가 없을 때 빈 상세 화면이 모든 클라이언트와 30개쯤의 폴더를 늘어놓지 않습니다. 제목에는 클라이언트 이름을 넣지 않고(`코딩 에이전트 기록 폴더를 찾지 못했습니다`), 지원하는 클라이언트를 한 줄로 보여 주며, 찾는 폴더는 그 줄의 도움말에 있습니다.
- The output card's per-client split lists clients largest first and folds those that don't fit beside Speed now into `+N`, so four or more clients no longer spill past the card. · 출력 카드의 클라이언트별 내역을 많은 순서로 보이고, 지금 속도 옆에 들어가지 않는 클라이언트는 `+N`으로 접어 클라이언트가 넷 이상이어도 카드 밖으로 넘치지 않습니다.
- Help texts that still named only Codex and Claude Code (loading, no active sessions, the output card's ⓘ and waiting captions) now speak of coding agents in general. · 아직 Codex·Claude Code만 말하던 도움말(기록 확인 중, 진행 중인 세션 없음, 출력 카드의 ⓘ와 대기 문구)을 코딩 에이전트 전반으로 고쳤습니다.
- The Average speed row in Settings now says what the item is (`Mean of measured session speeds, all clients`), since its bar label shows client icons instead of `AVG`. · 설정의 평균 속도 항목 줄에 이 항목이 무엇인지 적었습니다(`모든 클라이언트 세션의 실측 속도 평균`). 메뉴 막대에서는 `AVG` 대신 클라이언트 아이콘이 보이기 때문입니다.
- Gemini CLI: starting Gemini or a new chat no longer shows a phantom working turn; Esc-cancelled requests show as interrupted; mid-turn history compression keeps the turn's start and output; a resumed old session is no longer listed twice; out-of-range token counts can no longer crash the app. · Gemini CLI: 실행·새 대화만으로 작업 중 턴이 생기지 않고, Esc 취소는 중단으로, 턴 중 기록 압축은 턴 시작·출력을 유지하며, 이어 연 옛 세션이 두 줄로 나오지 않고, 범위를 벗어난 토큰 값으로 앱이 멈추지 않습니다.
- Roo Code / Kilo Code: a finished subtask completes instead of waiting for input for 24 h, and its parent shows as running an agent while it works; rows, details and speed help are labelled Roo Code, Kilo Code and Pi instead of Cline and omp. · Roo Code / Kilo Code: 끝난 하위 작업이 24시간 입력 대기로 남지 않고 완료되며, 그동안 부모 작업은 에이전트 실행 중으로 보입니다. 행·상세·속도 도움말에 Cline·omp 대신 Roo Code·Kilo Code·Pi로 표시합니다.
- omp / Pi: forked sessions stay top-level conversations instead of folding under the original as subagents; `PI_CODING_AGENT_DIR` is honoured. · omp / Pi: 포크한 세션이 원래 세션의 하위 에이전트로 접히지 않고 독립 대화로 남으며, `PI_CODING_AGENT_DIR`을 따릅니다.
- OpenCode: a request that failed with a large error page shows as interrupted instead of a stuck working turn; a busy database is read again instead of caching a wrong role; a relative `OPENCODE_DB` resolves inside OpenCode's data folder like OpenCode does; on Windows new activity is picked up even when no session was recent. · OpenCode: 큰 오류 페이지로 실패한 요청이 멈춘 작업 중 턴 대신 중단으로 표시되고, 바쁜 DB는 잘못된 역할을 캐시하지 않고 다시 읽으며, 상대 경로 `OPENCODE_DB`를 OpenCode처럼 데이터 폴더 기준으로 찾고, Windows에서 최근 세션이 없어도 새 활동을 감지합니다.
- Cline / Roo Code / Kilo Code: the project is found even when a pasted screenshot or large attachment comes first; large tasks are re-summarised at most every 5 s while streaming. · Cline / Roo Code / Kilo Code: 붙여넣은 스크린샷·큰 첨부가 앞에 있어도 프로젝트를 찾고, 스트리밍 중 큰 작업은 5초에 한 번만 다시 요약합니다.
- "Show Log File" now works for OpenCode, Amp, Cline/Roo/Kilo and older Gemini rows. · "기록 파일 보기"가 OpenCode·Amp·Cline/Roo/Kilo·옛 Gemini 행에서도 동작합니다.
- Windows: one oversized token total no longer freezes token updates for every client. · Windows: 토큰 합계 하나가 너무 커도 모든 클라이언트의 토큰 갱신이 멈추지 않습니다.
- Lower idle CPU: log folders are re-listed every 60 s instead of every 5 s, and a write to a session left out by the caps opens it at once. · 대기 중 CPU 감소: 로그 폴더를 5초가 아닌 60초마다 다시 훑고, 목록 한도 밖 세션에 기록이 생기면 바로 엽니다.
- Tool output, lock files and OpenCode snapshot writes in watched folders no longer wake a full log read (OpenCode's WAL still does). · 감시 폴더의 도구 출력·잠금 파일·OpenCode 스냅샷 기록은 더 이상 전체 로그 읽기를 깨우지 않습니다(OpenCode WAL은 계속 깨움).
- A quiet session still in a turn is no longer dropped when many clients list hundreds of logs. · 여러 클라이언트가 로그 수백 개를 나열해도 턴이 진행 중인 조용한 세션이 더 이상 빠지지 않습니다.
- One sessions rebuild per second instead of two; on macOS the menu bar is redrawn only when it changes. · 세션 목록 재구성을 초당 2회에서 1회로 줄였고, macOS에서는 메뉴 막대를 바뀔 때만 다시 그립니다.
- Faster first read of omp/Pi logs: tool results and side records are read from their first bytes, not decoded whole. · omp/Pi 로그 첫 읽기 가속: 도구 결과와 부가 기록을 통째로 해석하지 않고 앞부분만 읽습니다.
- Windows: one unreadable log no longer freezes every client's rows. · Windows: 읽을 수 없는 로그 하나가 모든 클라이언트 행을 멈추지 않습니다.

## 0.14.1

**macOS and Windows**

- A Codex subagent's measured speed now attaches to its own row and counts toward the Average speed; it used to be dropped and shown as a separate nameless measurement row. · Codex 하위 에이전트의 실측 속도가 이제 그 하위 에이전트 행에 붙고 평균 속도에도 들어갑니다. 전에는 빠지고 이름 없는 실측 행으로 따로 보였습니다.

## 0.14.0

**macOS and Windows**

- Other coding agents are now recognised automatically from their own data folders, with no setup: OpenCode, Gemini CLI, Qwen Code, Copilot CLI, Amp, Cline · Roo Code · Kilo Code, omp · Pi and Factory Droid show their sessions, turn state, model, project and output tokens next to Codex and Claude Code. OpenCode and omp record request durations, so their replies get a measured request tok/s and also feed the Average speed. · 다른 코딩 에이전트도 각자의 데이터 폴더로 자동 인식합니다. 설정은 필요 없습니다. OpenCode, Gemini CLI, Qwen Code, Copilot CLI, Amp, Cline·Roo Code·Kilo Code, omp·Pi, Factory Droid의 세션·턴 상태·모델·프로젝트·출력 토큰을 Codex·Claude Code와 함께 보여 줍니다. OpenCode와 omp는 요청 시간을 기록하므로 응답에 실측 요청 tok/s가 붙고 평균 속도에도 들어갑니다.
- The separate Codex speed and Claude speed items are gone; the **Average speed** item now shows which clients are contributing a fresh measured rate in place of `AVG`: one client's icon, or up to three icons overlapping like an avatar group (fastest first), named in its help (`Average speed 55.6 tokens per second · Codex, Claude Code`). Every client has its icon, and a Codex or Claude speed item you had turned on becomes the Average speed item. On one line the item is 81 pt wide (was 69) so `9999 tok/s` still fits beside three icons. · 따로 있던 Codex 속도·Claude 속도 항목을 없애고, **평균 속도** 항목이 `AVG` 자리에 지금 실측을 보태는 클라이언트를 보여 줍니다. 하나면 그 아이콘, 여럿이면 최대 세 개를 프로필 사진 묶음처럼 겹쳐(빠른 순) 그리고, 도움말에 이름을 붙입니다(`평균 속도 55.6 토큰/초 · Codex, Claude Code`). 모든 클라이언트에 아이콘이 있으며, 켜 두었던 Codex·Claude 속도 항목은 평균 속도 항목으로 바뀝니다. 한 줄에서는 폭이 81pt(이전 69pt)라 아이콘 세 개 옆에서도 `9999 tok/s`가 들어갑니다.

## 0.13.2

**macOS and Windows**

- The Codex and Claude speed items take less room: 56 pt on two lines and 69 pt on one (was 66 and 80), with the bar showing whole numbers from 100 tok/s up. · Codex·Claude 속도 항목의 폭을 줄였습니다(두 줄 56pt, 한 줄 69pt, 이전 66·80pt). 100 tok/s부터는 메뉴 막대에서 소수점 없이 표시합니다.
- New opt-in **Average speed** item (`AVG`): the mean tok/s of every session currently measured, across all clients, by the same freshness rule as **Speed now**; only measured rates are averaged, nothing is estimated. · 새 **평균 속도** 항목(`AVG`, 기본 꺼짐): **지금 속도**와 같은 규칙으로 지금 실측 중인 모든 클라이언트의 세션별 속도를 평균합니다. 실측값만 평균하며 추정하지 않습니다.

## 0.13.1

**macOS and Windows**

- The Codex and Claude speed items show the Codex and Claude app icons in their own colours instead of the generic `>_` and `✦` glyphs. · Codex·Claude 속도 항목이 일반 기호 `>_`·`✦` 대신 Codex·Claude 앱 아이콘을 원래 색 그대로 표시합니다.

## 0.13.0

**macOS and Windows**

- Settings › Menu Bar (Widget on Windows) can show Codex and Claude speed: a `>_` or `✦` glyph and that client's current speed in tok/s by the dashboard's Speed now rule, or `—` without a fresh measurement. Off by default. · 설정 › 메뉴 막대(Windows는 위젯)에서 Codex·Claude 속도 항목을 켤 수 있습니다. `>_`·`✦` 기호와 그 클라이언트의 현재 속도(tok/s)를 상세 화면의 지금 속도와 같은 규칙으로 보여 주고, 최근 실측이 없으면 `—`로 표시합니다. 기본은 꺼져 있습니다.

**Windows (preview)**

- Settings has a Widget tab like the Mac's Menu Bar tab: pick a preset and layout, turn items on or off, and reorder them by dragging, Alt+↑/↓ or right-click. The quick menu gains Layout too. · 설정에 Mac의 메뉴 막대 탭과 같은 위젯 탭이 생겼습니다. 프리셋과 표시 방식을 고르고, 항목을 켜고 끄며, 끌거나 Alt+↑·↓, 우클릭으로 순서를 바꿉니다. 빠른 메뉴에도 표시 방식이 생겼습니다.
- Show character in widget on the Character tab (or Character › Show in Widget in the quick menu) hides the character in the widget; the tray icon always shows it. · 캐릭터 탭의 위젯에 캐릭터 표시(빠른 메뉴의 캐릭터 › 위젯에 표시)로 위젯에서 캐릭터를 숨길 수 있습니다. 알림 영역 아이콘에는 항상 표시됩니다.
- The widget can be 100 to 300 % in size: set it in Settings › Widget, with Widget Size in the right-click menu, or with Ctrl + mouse wheel over the widget. · 위젯 크기를 100–300 % 사이에서 고를 수 있습니다. 설정 › 위젯, 우클릭 메뉴의 위젯 크기, 위젯 위에서 Ctrl+마우스 휠로 바꿉니다.
- When the widget grows or shrinks (size, layout, items or display scale), it keeps its nearest screen edges in place and returns to the same spot after a restart. · 크기·표시 방식·항목·디스플레이 배율이 바뀌어 위젯이 커지거나 작아져도 가까운 화면 가장자리를 기준으로 자리를 지키고, 다시 실행해도 같은 자리로 돌아옵니다.
- Restore Defaults also resets the widget's layout, items, size and Show character in widget; showing the widget and its position stay as they are. · 기본값으로 되돌리기가 위젯의 표시 방식·항목·크기와 위젯에 캐릭터 표시도 되돌립니다. 위젯 표시 여부와 위치는 그대로입니다.
- The widget starts on two lines like the Mac menu bar; if you never changed its layout, it switches to two lines after this update. · 위젯이 Mac 메뉴 막대처럼 두 줄 배치로 시작합니다. 배치를 바꾼 적이 없다면 이번 업데이트 뒤 두 줄로 바뀝니다.
- Drag the dashboard by its header or an empty spot to detach it into a window you can move, like dragging the Mac popover into a panel; the window remembers its place and height. · 상세 화면의 머리글이나 빈 곳을 잡고 끌면 Mac에서 팝오버를 끌어 패널로 분리하듯 옮길 수 있는 창으로 분리되고, 창은 위치와 높이를 기억합니다.

## 0.12.0

**macOS and Windows**

- Live usage limits (on by default, Settings › Telemetry) check the Codex and Claude limits with OpenAI and Anthropic using Codex and Claude Code's saved sign-in, every minute while in use and every 10 minutes otherwise, show fresh values as `live`, and keep the Claude token in memory only, never storing, logging or refreshing it. · 실시간 한도 확인(기본 켜짐, 설정 › 실측)이 Codex·Claude Code에 저장된 로그인으로 OpenAI·Anthropic에 사용 중에는 1분, 평소에는 10분마다 Codex·Claude 한도를 확인해 새 값을 `실시간`으로 보이며, Claude 토큰은 메모리에만 두고 저장·기록·갱신하지 않습니다.
- The collector rejects requests whose Host isn't `127.0.0.1` or `localhost`, so a web page using DNS rebinding can't read the readings. · 수집기가 Host가 `127.0.0.1`·`localhost`가 아닌 요청을 거부해, DNS 리바인딩을 쓰는 웹페이지가 실측 값을 읽지 못합니다.
- Up to 256 recent logs stay tracked, so many subagents no longer make sessions flicker or get re-read. · 최근 로그를 256개까지 계속 추적해, 하위 에이전트가 많아도 세션이 깜빡이거나 다시 읽히지 않습니다.
- The restart notice reads "Restart Codex and Claude Code for speed", and the Korean text calls the dashboard 상세 화면 everywhere, captions MCP tools as MCP 도구 실행 and fixes the particle in "HTTP 500 오류로". · 재시작 안내가 'Codex·Claude Code 재시작 후 속도 표시'로 바뀌고, 한국어 문구는 대시보드를 어디서나 상세 화면으로 부르며, MCP 도구 캡션을 'MCP 도구 실행'으로, 'HTTP 500 오류로'의 조사를 바로잡았습니다.

**macOS**

- The ⋯ menu in the dashboard header uses the same secondary tone as the gear. · 상세 화면 헤더의 ⋯ 메뉴가 톱니와 같은 보조 색을 씁니다.

**Windows (preview)**

- A widget on screen shows what the Mac menu bar shows, since the taskbar can't show text: the character, the AI status and session count, or the Two Lines and One Line layouts picked by preset in Settings › General. · 작업 표시줄에는 글자를 넣을 수 없어, Mac 메뉴 막대처럼 캐릭터와 AI 상태·세션 수를 보여 주는 위젯을 화면 위에 띄웁니다. 설정 › 일반의 프리셋으로 두 줄·한 줄 배치도 고를 수 있습니다.
- Drag the widget anywhere: it snaps to screen edges, remembers its place for each monitor setup, never takes the focus and hides while a full-screen app is in front. Click opens the dashboard, right-click the quick menu. · 위젯은 끌어서 아무 곳에나 둘 수 있습니다. 화면 가장자리에 붙고, 모니터 구성마다 위치를 기억하며, 포커스를 가져가지 않고, 전체 화면 앱이 앞에 있는 동안에는 숨습니다. 클릭하면 상세 화면이, 우클릭하면 빠른 메뉴가 열립니다.
- To hide it, choose Hide Widget from its right-click or tray menu, or turn off Show widget on screen in Settings › General. · 숨기려면 위젯이나 알림 영역 아이콘의 우클릭 메뉴에서 위젯 숨기기를 누르거나, 설정 › 일반에서 화면에 위젯 표시를 끕니다.
- Divider lines and card borders one pixel thin no longer vanish at 100 % scaling. · 100 % 배율에서 1픽셀 두께의 구분선과 카드 테두리가 사라지지 않습니다.
- The waiting status in Settings › Telemetry is drawn as an outline ring. · 설정 › 실측의 대기 상태를 빈 고리로 그립니다.
- `TokenCat.exe` has crisp 16 and 32 px icons. · `TokenCat.exe`의 16·32 px 아이콘이 선명합니다.
- Pressing Alt+F4 on the dashboard hides it instead of making the next open crash. · 상세 화면에서 Alt+F4를 누르면 숨기며, 다음에 열 때 종료되지 않습니다.
- Titles and captions in the output card share a baseline. · 출력 카드의 제목과 캡션 기준선이 맞습니다.

**Docs**

- The README has macOS and Windows download buttons at the top and clearer first-launch and Windows install steps. · README 맨 위에 macOS·Windows 내려받기 버튼을 두고, 처음 열 때와 Windows 설치 순서를 더 알기 쉽게 고쳤습니다.

## 0.11.2

**macOS**

- The Codex limit row no longer hides a nearly used-up 5-hour window behind an older session's weekly one (Windows too). · Codex 한도 행이 거의 다 쓴 5시간 창을 오래된 세션의 주간 창 뒤에 숨기지 않습니다(Windows도 같음).
- A notification for a plan waiting for approval says so, like the dashboard (Windows too). · 계획 승인 대기 알림이 상세 화면처럼 계획 승인 대기라고 알립니다(Windows도 같음).
- The cat no longer plays its content motion when a turn is interrupted or ends in an API error, a 429 limit included (Windows too). · 턴이 중단되거나 API 오류(429 한도 포함)로 끝나면 캐릭터가 만족 동작을 하지 않습니다(Windows도 같음).
- Setting the clock back no longer pauses token sampling or ignores clicks on the menu bar icon (the tray icon on Windows too). · 시계를 뒤로 돌려도 토큰 샘플링이 멈추거나 메뉴 막대 아이콘 클릭이 무시되지 않습니다(Windows 알림 영역 아이콘도 같음).
- A `settings.json` with duplicate keys is left unchanged instead of losing the env that's in use (on Windows it no longer fails or quits at launch). · 키가 중복된 `settings.json`은 쓰이는 env를 지우지 않고 그대로 둡니다(Windows는 실패하거나 시작 중 종료되지 않음).
- A record stamped in the future or a clock set back no longer freezes Claude sessions or shows a running Codex turn as stale (Windows too). · 미래 시각 기록이나 시계 역행 뒤에도 Claude 세션이 멈추거나 진행 중인 Codex 턴이 오래된 것으로 보이지 않습니다(Windows도 같음).
- Active subagents past the first 64 no longer trigger a full rescan on every write (Windows too). · 64개를 넘는 활성 하위 에이전트가 기록할 때마다 전체를 다시 찾지 않습니다(Windows도 같음).
- Prompts up to 1 MiB start a turn, after a relaunch too (Windows too). · 1 MiB까지의 프롬프트는 다시 실행한 뒤에도 턴 시작으로 잡습니다(Windows도 같음).
- With an update notice and the restart prompt together, the English dashboard no longer clips at both sides (Windows too). · 업데이트 알림과 재시작 안내가 함께 떠도 영어 상세 화면 좌우가 잘리지 않습니다(Windows도 같음).
- The selected session row has an accent outline, and VoiceOver reads the session picked with ↑↓ (Windows and Narrator too). · 선택한 세션 행에 강조색 테두리가 생기고, ↑↓로 고른 세션을 VoiceOver가 읽습니다(Windows와 내레이터도 같음).
- With full keyboard access, the copy button in row details shows focus and the "more" rows leave the Tab order (↑↓ and Return reach them); VO-Space opens a Measurement row. · 전체 키보드 접근에서 행 상세의 복사 버튼에 포커스가 보이고 '더 보기' 행은 Tab 순서에서 빠지며(↑↓와 Return으로 갑니다), VO-Space로 실측 행을 엽니다.

**Windows (preview)**

- Narrator reads session, limit and meter rows, the on/off state of Settings switches, character and motion choices by name with the selected one, and text buttons by their visible label. · 내레이터가 세션·한도·미터 행, 설정 스위치의 켜짐/꺼짐, 캐릭터·움직임 선택지의 이름과 선택 상태, 텍스트 버튼의 보이는 글자를 읽습니다.
- Open TokenCat at login says to quit before moving the app, and a moved `TokenCat.exe` is no longer registered and shown as on. · 로그인 시 TokenCat 열기 안내가 앱을 옮기기 전에 종료하라고 알려 주고, 옮겨진 `TokenCat.exe`를 등록하거나 켜짐으로 보이지 않습니다.
- The English tray tooltip keeps the AI line with Input needed within its 127-character limit. · 영어 알림 영역 툴팁이 127자 제한 안에서 입력 필요가 있는 AI 줄을 남깁니다.
- Double-clicking the tray icon opens the flyout instead of closing it at once. · 알림 영역 아이콘을 더블클릭하면 플라이아웃이 바로 닫히지 않고 열립니다.
- The tray and flyout menus follow a light/dark switch while running. · 실행 중 라이트/다크를 바꾸면 알림 영역 메뉴와 플라이아웃 메뉴도 따라 바뀝니다.
- Open, a notification, a second launch and Show Welcome Again open the flyout at the taskbar's corner. · 열기·알림·두 번째 실행·처음 안내 다시 보기가 플라이아웃을 작업 표시줄 쪽 모서리에 엽니다.
- A time zone change updates Today, Yesterday and times without a restart, records nested deeper than 64 levels are read as on macOS, and the footer's update item no longer overlaps a status that grows later. · 시간대를 바꾸면 다시 실행하지 않아도 오늘·어제와 시각이 바뀌고, 64단보다 깊이 중첩된 기록도 macOS처럼 읽으며, 하단 업데이트 항목이 나중에 길어진 상태 글자와 겹치지 않습니다.

**CI**

- Pushes and pull requests that touch the Swift code build the Mac app and run its checks, and a release also waits for both platforms' telemetry lifecycle checks and the Windows snapshots. · Swift 코드를 바꾸는 푸시와 PR마다 Mac 앱을 빌드해 검사하고, 릴리스는 두 플랫폼의 실측 수명 주기 검사와 Windows 스냅숏까지 통과해야 게시됩니다.

## 0.11.1

**macOS**

- The session list no longer fills up with unnamed telemetry-only rows (Windows too). · 세션 목록이 이름 없는 실측 전용 행으로 채워지지 않습니다(Windows도 같음).
- When space is short, Speed now keeps the session name, so it no longer reads as a combined speed (Windows too). · 자리가 좁아도 지금 속도에 세션 이름이 남아 여러 세션을 합친 속도처럼 읽히지 않습니다(Windows도 같음).
- The disconnect command in Settings shows the app's actual path. · 설정의 실측 해제 명령이 앱의 실제 경로를 보여 줍니다.
- The menu bar tooltip and VoiceOver count working sessions the way the dashboard header does (Windows too). · 메뉴 막대 툴팁과 VoiceOver의 진행 수가 상세 화면 헤더와 같습니다(Windows도 같음).
- Critical memory pressure has its own icon, not only its own color. · 메모리 압력 위험을 색뿐 아니라 아이콘으로도 구분합니다.
- The restart prompt at the bottom names the client to restart (Windows too). · 하단 재시작 안내가 다시 실행할 클라이언트를 알려 줍니다(Windows도 같음).
- Reading logs uses less CPU. · 로그 읽기의 CPU 사용이 줄었습니다.
- After a relaunch, subagents from the last hour are no longer missing (Windows too). · 다시 실행한 뒤에도 최근 1시간의 하위 에이전트가 빠지지 않습니다(Windows도 같음).

**Windows (preview)**

- Row text is no longer clipped at the bottom (a thousands comma looked like a period), mixed text sizes share a baseline, and Korean wraps between words. · 행 글자 아래가 잘려 천 단위 쉼표가 마침표처럼 보이던 문제, 크기가 다른 글자의 기준선, 단어 중간의 한국어 줄바꿈을 고쳤습니다.
- The dashboard scrolls when it's taller than the screen, and the system meters, the CPU peak mark and the tray dots at 200 % are sized and placed correctly. · 화면보다 긴 상세 화면은 스크롤되고, 시스템 미터·CPU 최고 표시·200 % 알림 영역 점의 크기와 위치를 바로잡았습니다.
- Settings no longer lose keyboard focus and clicks every second, keyboard focus shows in dark mode, and the Apps key or Shift+F10 opens a session row's menu. · 설정에서 키보드 포커스와 클릭이 매초 사라지지 않고, 다크 모드에서 키보드 포커스가 보이며, Apps 키나 Shift+F10으로 세션 행 메뉴를 엽니다.
- A `settings.json` that can't be written no longer quits the app. · `settings.json`을 쓸 수 없어도 앱이 종료되지 않습니다.
- The tray icon, a second launch, a notification or Open brings back a minimized dashboard window. · 알림 영역 아이콘, 두 번째 실행, 알림, 열기로 최소화한 대시보드 창을 다시 띄웁니다.
- Open TokenCat at login shows off when the startup entry points to another copy of `TokenCat.exe`. · 시작 프로그램 항목이 다른 `TokenCat.exe`를 가리키면 로그인 시 TokenCat 열기가 꺼짐으로 보입니다.
- The first-launch card no longer says it wrapped the Claude Code status line. · 처음 실행 카드가 Claude Code 상태 표시줄을 감쌌다고 말하지 않습니다.

**Docs**

- Windows install: extract the whole zip, `LICENSE` included; the PowerShell command creates the folder. The notes no longer promise Windows on Arm. · Windows 설치: `LICENSE`까지 zip 전체를 풀고, PowerShell 명령이 폴더를 만듭니다. 릴리스 노트에서 Arm용 Windows 문구를 지웠습니다.

## 0.11.0

- Windows preview: TokenCat also runs in the Windows 10 and 11 (x64) notification area, as `TokenCat-Windows.zip` on the same release. · Windows 미리보기: Windows 10·11(x64) 알림 영역에서도 실행되며, 같은 릴리스에 `TokenCat-Windows.zip`으로 올립니다.
- macOS: same as 0.10.1 (version number only). · macOS: 0.10.1과 같습니다(버전 번호만 변경).
