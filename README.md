# explite

가벼운 Windows용 다중 창 파일 탐색기입니다. 한 창을 최대 4칸으로 나누고, 칸마다 탭을 열 수 있습니다.
설치 없이 `explite.exe` 파일 하나로 실행합니다. 광고가 없는 무료 프로그램입니다.

*A light multi-pane file explorer for Windows, written in Rust on plain Win32. One exe, no ads, free. The interface comes in 9 languages.*

![explite 화면: 4칸으로 나눈 창과 파일 검색](.github/screenshot.png)

## 할 수 있는 일

- **화면 나누기**: 1~4칸으로 나누고 경계선을 끌어 크기를 바꿉니다. 칸마다 탭을 여러 개 엽니다.
- **Windows 탐색기와 같은 폴더 화면**: 우클릭 메뉴와 아이콘 표시를 Windows에서 그대로 가져옵니다. WSL과 네트워크 경로도 열립니다.
- **폴더 트리**: 즐겨찾기를 함께 보여주고, 스크롤해도 상위 폴더가 맨 위에 고정됩니다.
- **빠른 파일 검색**: [Everything](https://www.voidtools.com)으로 PC 전체를 이름으로 찾고, 형식별로 거릅니다.
- **어디서나 검색**: 다른 프로그램을 쓰다가도 `Ctrl+Alt+Space`로 검색창을 엽니다.
- **네트워크·클라우드 폴더 검색**: 설정에서 등록한 폴더를 색인합니다. 처음에는 시간이 걸립니다.
- **색상 테마 12가지**, 단축키 변경, 한국어를 포함한 9개 언어

## 검색어 쓰는 법

| 입력 | 뜻 |
|---|---|
| `배관 해석` | 둘 다 들어간 이름 |
| `배관 \| 해석` | 하나라도 들어간 이름 |
| `배관 !초안` | "초안"이 들어간 것은 제외 |
| `"배관 해석"` | 붙은 문구 그대로 |
| `path:과제 배관` | 폴더 경로에서도 찾기 |
| `*.dwg` | 와일드카드 |

## 기본 단축키

| 키 | 동작 |
|---|---|
| `Alt+1` ~ `Alt+4` | 1~4칸으로 나누기 |
| `Alt+방향키` | 옆 칸으로 이동 |
| `Ctrl+T` / `Ctrl+W` | 새 탭 / 탭 닫기 |
| `Ctrl+Shift+T` | 닫은 탭 다시 열기 |
| `Ctrl+B` | 폴더 트리 열고 닫기 |
| `Ctrl+Shift+F` | 파일 검색 |
| `Ctrl+L` | 주소창 |
| `Ctrl+Alt+Space` | 어디서나 검색 |

단축키는 설정에서 바꿀 수 있습니다. 오른쪽 위 `?` 버튼을 누르면 사용법 안내가 나옵니다.

## 저장 위치

- 설정: `%APPDATA%\explite`
- 검색 색인과 함께 들어 있는 Everything: `%LOCALAPPDATA%\explite`

지우려면 explite를 종료한 뒤 `explite.exe`와 위 두 폴더를 삭제합니다.
"Windows 시작 시 실행"을 켰다면 먼저 설정에서 끄세요.

## 직접 빌드하기

[Rust](https://rustup.rs)(MSVC)가 설치된 Windows에서 실행합니다.

```
cargo build --release
```

`target\release\explite.exe`가 만들어집니다.

## 라이선스

explite는 [MIT 라이선스](LICENSE)입니다. 함께 들어 있는 Everything과 라이브러리의 라이선스는
[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)에 있습니다. 실행 파일을 나눠 줄 때 두 파일을 함께 넣어 주세요.

explite는 voidtools와 관계없는 개인 프로젝트입니다.
