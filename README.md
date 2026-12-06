# ModForge

**English** | [한국어](#한국어)

---

## English

A Rust + egui desktop application for preparing and building Minecraft Fabric mod projects from ZIP files.

### Features

- Retrieves Minecraft version information from the Mojang version manifest.
- Supports Korean and English interface languages.
- Displays and copies a built-in AI prompt (v3) for Fabric mod generation. The prompt follows the selected Minecraft version and language.
- Imports Fabric mod projects from ZIP files.
- Extracts projects and updates the `minecraft_version` setting.
- Checks Fabric Loom compatibility before building (see below).
- Runs `gradlew.bat clean build --no-daemon` and displays the log.
- Copies the resulting mod JAR into `ModForge-output`.

### Loom compatibility check

Minecraft 26.1 and newer are non-obfuscated and use the `net.fabricmc.fabric-loom` plugin ID. Minecraft 1.21.11 and older use a remap setup such as `net.fabricmc.fabric-loom-remap`.

- Before building, ModForge reads the project's `build.gradle(.kts)` (read-only) and compares the applied Loom plugin ID with the selected Minecraft version. A mismatch is reported in the build log. ModForge does not rewrite plugin IDs.
- `modImplementation` is a Fabric Loom configuration, so ModForge does **not** remove it up front.
- Only if Gradle itself reports `Could not find method modImplementation()`, ModForge works out the cause:
  - No Loom plugin detected, or a plugin generation that does not match the Minecraft version: the cause is reported and the build script is **not** modified.
  - The correct non-obfuscated Loom plugin is applied for Minecraft 26.1+: `modImplementation` is replaced with `implementation` (as in the official example) and the build is retried once. The change is written to the build log.
- ModForge changes only `minecraft_version` in `gradle.properties`. If it differs from the value in the ZIP, this is logged. Loader, Fabric API, and Loom versions are left as the ZIP defines them.

### Requirements

- Rust and Cargo
- A compatible Java Development Kit (JDK). The built-in prompt assumes JDK 26.
- Internet connection for version information and Gradle dependencies

### Build

```
cargo build --release
```

The executable is generated at:

```
target/release/modforge.exe
```

To run during development:

```
cargo run
```

### Project Structure

- `src/main.rs` — Application source code (including the AI prompts)
- `Cargo.toml` — Rust dependencies and configuration
- `Cargo.lock` — Locked dependency versions
- `README.md` — Documentation (English / Korean)

### Notes

- Build success depends on the imported project's Gradle configuration, Fabric versions, and installed JDK.
- Gradle build scripts can execute code on your PC. Build ZIPs only from sources you trust.
- Do not upload passwords, API keys, or access tokens.

### License

No license has been specified yet.

---

## 한국어

ZIP 파일로 가져온 마인크래프트 Fabric 모드 프로젝트를 준비하고 빌드하는 Rust + egui 데스크톱 애플리케이션입니다.

### 기능

- Mojang 버전 매니페스트에서 마인크래프트 버전 정보를 가져옵니다.
- 한국어와 영어 인터페이스를 지원합니다.
- Fabric 모드 생성용 AI 프롬프트(v3)를 앱에 내장해 표시하고 복사할 수 있습니다. 프롬프트는 선택한 마인크래프트 버전과 언어에 맞게 바뀝니다.
- ZIP 파일에서 Fabric 모드 프로젝트를 가져옵니다.
- 프로젝트를 압축 해제하고 `minecraft_version` 설정을 갱신합니다.
- 빌드 전에 Fabric Loom 호환성을 확인합니다(아래 참고).
- `gradlew.bat clean build --no-daemon`을 실행하고 로그를 표시합니다.
- 빌드된 모드 JAR을 `ModForge-output` 폴더로 복사합니다.

### Loom 호환성 확인

마인크래프트 26.1 이상은 비난독화 버전이며 `net.fabricmc.fabric-loom` 플러그인 ID를 사용합니다. 1.21.11 이하는 `net.fabricmc.fabric-loom-remap` 같은 remap 구성을 사용합니다.

- 빌드 전에 프로젝트의 `build.gradle(.kts)`를 읽기 전용으로 확인하고, 적용된 Loom 플러그인 ID가 선택한 마인크래프트 버전과 맞는지 비교합니다. 맞지 않으면 빌드 로그에 알려 줍니다. 플러그인 ID는 임의로 고치지 않습니다.
- `modImplementation`은 Fabric Loom이 제공하는 구성이므로 ModForge는 이를 미리 제거하지 **않습니다**.
- Gradle이 `Could not find method modImplementation()` 오류를 직접 보고한 경우에만 원인을 구분합니다.
  - Loom 플러그인이 감지되지 않았거나 마인크래프트 버전과 세대가 맞지 않는 경우: 원인만 알려 주고 빌드 스크립트는 **수정하지 않습니다**.
  - 26.1 이상에서 올바른 비난독화 Loom 플러그인이 적용된 경우: 공식 예제처럼 `modImplementation`을 `implementation`으로 바꾸고 빌드를 한 번 다시 실행합니다. 이 변경은 빌드 로그에 기록됩니다.
- ModForge는 `gradle.properties`의 `minecraft_version`만 변경합니다. ZIP에 적힌 값과 다르면 로그에 알려 주며, Loader·Fabric API·Loom 버전은 ZIP에 정의된 그대로 둡니다.

### 요구 사항

- Rust 및 Cargo
- 호환되는 Java Development Kit (JDK). 내장 프롬프트는 JDK 26을 기준으로 합니다.
- 버전 정보 조회와 Gradle 의존성 다운로드를 위한 인터넷 연결

### 빌드

```
cargo build --release
```

실행 파일은 다음 위치에 생성됩니다.

```
target/release/modforge.exe
```

개발 중에 실행하려면:

```
cargo run
```

### 프로젝트 구조

- `src/main.rs` — 애플리케이션 소스 코드(AI 프롬프트 포함)
- `Cargo.toml` — Rust 의존성 및 설정
- `Cargo.lock` — 고정된 의존성 버전
- `README.md` — 문서(영어 / 한국어)

### 참고 사항

- 빌드 성공 여부는 가져온 프로젝트의 Gradle 설정, Fabric 버전, 설치된 JDK에 따라 달라집니다.
- Gradle 빌드 스크립트는 PC에서 코드를 실행할 수 있습니다. 신뢰하는 ZIP만 빌드하세요.
- 비밀번호, API 키, 액세스 토큰은 업로드하지 마세요.

### 라이선스

아직 라이선스가 지정되지 않았습니다.
