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

## 공용 UI 키트

색상과 크기는 `../kit/tokens.json`, 한영 문구는 `../kit/i18n.json`, 펫 이름·설명·팔레트·프레임은 `../kit/pets.json`에서 변경합니다. Windows 프로젝트가 세 파일을 어셈블리에 포함하므로 수정 후 다시 빌드합니다. `UIKit/`의 테마, 문구, 스프라이트 로더와 WPF 컴포넌트를 위젯과 플라이아웃이 공유합니다.

펫을 클릭하거나 포인터로 쓰다듬으면 잠깐 뛰어오릅니다. 연속 입력은 최대 6회까지 겹칩니다. 위젯을 클릭하면 반응과 동시에 플라이아웃을 엽니다. 실측 속도 40토큰/초부터 속도선이 생기며, 100토큰/초 이상 또는 동시 작업 3개 이상이면 더 빠르게 달립니다. 실측값이 없으면 작업 수에 따라 움직여도 속도 표시는 그대로 `—`입니다.

달리기와 클릭 반응은 화면 그리기 주기에 맞춰 최대 60fps를 목표로 합니다. 창을 숨기면 그리기를 멈추고, Windows 애니메이션 효과를 끄면 표정과 하트만 잠깐 나타납니다. `previews/motion-dark.png`에서 수면, 미측정, 중속, 고속, 연속 클릭 상태를 비교할 수 있습니다.

생성 속도와 위젯 AVG의 청록색 속도선은 실측 속도에 따라 빨라지고 길어집니다. 작업 중인 세션은 속도 왼쪽에서 작은 불꽃이 피어납니다. 오늘의 토큰 양은 로그 척도로 금빛 별의 밀도와 밝기에 반영하며 1천만 토큰에서 최대가 됩니다. 위젯의 주황색 불꽃은 CPU 사용량에 따라 빠르게 솟고 보라색 버블은 RAM 사용량에 따라 촘촘해집니다. 생성이 멈춰도 누적량과 시스템 사용량은 각 지표를 따라 움직입니다. Windows 애니메이션 효과를 끄면 모든 지표 입자가 사라집니다.

## 배포

`./package.ps1`은 Rust 릴리스 DLL을 리소스에 포함한 자체 포함형 단일 EXE를 발행하고, 자체 테스트를 통과하면 `dist/TokenCat-Windows.zip`에 `TokenCat.exe`와 `LICENSE`만 넣습니다. v2 업데이트 경로와 호환되도록 실행 파일 이름을 유지합니다.

단일 EXE는 시작 시 내장 DLL과 캐시 파일의 SHA-256을 비교합니다. 필요하면 `%LOCALAPPDATA%\TokenCat\native\<버전>\tokencat_ffi.dll`을 교체한 뒤 절대 경로로 로드합니다. 앱 버전은 루트 Cargo 워크스페이스와 일치합니다. `--after-update`와 `--updated-from`은 단일 인스턴스 검사 전에 코어로 넘깁니다.
