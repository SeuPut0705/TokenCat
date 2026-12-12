# TokenPet for Windows

.NET 10 WPF와 WinForms 알림 영역 아이콘을 사용하는 Windows x64 클라이언트입니다. 세션 수집, 토큰·비용 합계, 속도 측정, 시스템 지표, 업데이트 검증과 교체는 모두 `tokencat_ffi.dll`이 담당합니다.

## 빌드와 확인

Windows에서 .NET 10 SDK, Rust MSVC 도구 체인을 준비하고 이 디렉터리에서 실행합니다.

```powershell
cargo build -p tokencat-ffi --locked
dotnet build -c Release
$exe = '.\bin\Release\net10.0-windows\win-x64\TokenCat.exe'
& $exe --self-test | Out-Host
& $exe --render-previews | Out-Host
```

개발 빌드는 Cargo의 대상 폴더에서 DLL을 EXE 옆으로 복사합니다. Release 구성은 release DLL을 우선하고 없으면 debug DLL을 사용합니다. DLL 경로는 `-p:NativeDll=...`로 직접 지정할 수 있습니다.

- `--self-test`는 UI를 시작하기 전에 오프라인 Rust 테스트와 테마, 한영 문구, 모든 펫 프레임, 스냅샷 표시 검사를 실행합니다.
- `--render-previews [폴더]`는 수집기를 시작하거나 창을 표시하지 않고 실제 WPF 트리를 예시 데이터로 그립니다. 기본 저장 폴더는 `previews`입니다.
- 인수 없이 시작하면 트레이와 미니 위젯이 표시됩니다. 위젯은 드래그해 이동하고 클릭해 플라이아웃을 엽니다. 트레이를 우클릭하면 위젯 표시와 종료를 선택할 수 있습니다.

언어와 자동 확인은 코어의 전체 설정을 읽어 해당 값만 갱신합니다. 자동 확인을 변경하면 새 수집기 설정을 적용하려고 코어를 다시 시작합니다. 테마, 펫, 위젯 표시와 위치는 `%LOCALAPPDATA%\TokenCat\windows.json`에 따로 저장합니다.

## 배포

`./package.ps1`은 Rust 릴리스 DLL을 리소스에 포함한 자체 포함형 단일 EXE를 발행하고, 자체 테스트를 통과하면 `dist/TokenCat-Windows.zip`에 `TokenCat.exe`와 `LICENSE`만 넣습니다. v2 업데이트 경로와 호환되도록 실행 파일 이름을 유지합니다.

단일 EXE는 시작 시 내장 DLL과 캐시 파일의 SHA-256을 비교합니다. 필요하면 `%LOCALAPPDATA%\TokenCat\native\<버전>\tokencat_ffi.dll`을 교체한 뒤 절대 경로로 로드합니다. 앱 버전은 루트 Cargo 워크스페이스와 일치합니다. `--after-update`와 `--updated-from`은 단일 인스턴스 검사 전에 코어로 넘깁니다.
