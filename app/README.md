# TokenCat v2 앱

Tauri v2 + React + TypeScript + Vite로 만든 데스크톱 앱입니다. Rust 셸(`src-tauri/`)이
`tokencat-daemon`의 중앙 허브를 프로세스 안에 직접 띄우고, 스냅샷을 프런트엔드와 트레이로 보냅니다.

## 구조

| 경로 | 내용 |
|---|---|
| `src/` | React UI. `bridge.ts`가 Tauri IPC와 데모 허브를 같은 인터페이스로 감쌉니다. |
| `src/demo.ts` | 브라우저 미리보기용 데모 허브. 실제 허브와 같은 규칙(실측 속도만 표시)을 따릅니다. |
| `src-tauri/src/app.rs` | 허브 기동, `tokencat://snapshot` · `tokencat://status` 이벤트 브리지 |
| `src-tauri/src/tray.rs` | 기분별 트레이 아이콘(코드로 그림), 툴팁, 우클릭 메뉴 |
| `src-tauri/src/window.rs` | 트레이 플라이아웃 ↔ 대시보드 창 전환과 위치 |
| `src-tauri/src/commands.rs` | IPC 명령 |
| `src-tauri/src/update.rs` | 원클릭 업데이트와 업데이트 후 정리 |
| `previews/` | `?demo=1`로 렌더링한 미리보기 스크린샷 |

## 명령

```sh
npm install          # 이 폴더의 의존성만 설치
npm run dev          # 브라우저 미리보기 (Tauri IPC가 없으면 자동으로 데모 모드)
npm run build        # 타입 검사 + dist/ 빌드
npm run tauri dev    # 앱 실행 (Vite 개발 서버 사용)
cargo build -p tokencat-app   # dist/를 포함한 단일 실행 파일 (먼저 npm run build)
```

`cargo build`는 `dist/`를 실행 파일에 넣으므로 `npm run build`가 먼저 필요합니다.

## 미리보기 주소

`?demo=1`을 붙이면 Tauri 안에서도 데모 데이터로 렌더링합니다.

- `?demo=1&theme=dark|light&lang=ko|en`
- `?demo=1&skin=snow|cheese|tuxedo|calico` (캐릭터 스킨)
- `?demo=1&view=dashboard` · `?demo=1&view=settings`
- 데모에서는 고양이를 누르면 기분(작업·대기·오류·유휴·수면)이 순서대로 바뀝니다.

## 실행 인자

| 인자 | 동작 |
|---|---|
| `--self-test` | 허브 자체 점검과 앱 설정·리소스 검사를 하고 `PASS`를 출력한 뒤 종료합니다. 창을 만들지 않습니다. |
| `--hidden` | 플라이아웃을 열지 않고 트레이에서만 시작합니다. |
| `--version` | 버전을 출력합니다. |
| `--after-update <pid>` · `--updated-from <version>` | 업데이터가 넘기는 인자. 이전 버전의 잔여 파일을 백그라운드에서 정리합니다. |

## IPC

명령: `get_snapshot`, `get_config`, `get_hub_status`, `save_config`, `check_update_now`,
`apply_update_now`, `set_window_mode`.

`save_config`는 언어만 바뀌면 바로 적용하고, 그 외 변경은 허브를 새 설정으로 다시 시작합니다.
새 설정으로 허브가 뜨지 않으면(예: 포트 충돌) 이전 설정으로 되돌리고 오류를 돌려줍니다.

`tauri.conf.json`의 `version`은 워크스페이스 버전과 같아야 합니다. `--self-test`가 이를 검사합니다.
