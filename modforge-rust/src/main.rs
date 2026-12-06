use eframe::egui;
use serde::Deserialize;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Language {
    Korean,
    English,
}

impl Language {
    fn text(self, ko: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Korean => ko,
            Self::English => en,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct VersionManifest {
    latest: LatestVersions,
    versions: Vec<GameVersion>,
}

#[derive(Debug, Clone, Deserialize)]
struct LatestVersions {
    release: String,
    snapshot: String,
}

#[derive(Debug, Clone, Deserialize)]
struct GameVersion {
    id: String,
    #[serde(rename = "type")]
    kind: String,
}

enum AppMessage {
    Versions(Result<VersionManifest, String>),
    Log(String),
    BuildFinished(Result<PathBuf, String>),
}

struct ModForgeApp {
    language: Language,
    zip_path: Option<PathBuf>,
    selected_version: String,
    version_search: String,
    show_snapshots: bool,
    versions: Vec<GameVersion>,
    latest_release: String,
    latest_snapshot: String,
    version_loading: bool,
    version_error: Option<String>,
    prompt_preview: String,
    build_running: bool,
    build_logs: Vec<String>,
    status: String,
    output_path: Option<PathBuf>,
    tx: Sender<AppMessage>,
    rx: Receiver<AppMessage>,
}

impl ModForgeApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            language: Language::Korean,
            zip_path: None,
            selected_version: String::new(),
            version_search: String::new(),
            show_snapshots: false,
            versions: Vec::new(),
            latest_release: String::new(),
            latest_snapshot: String::new(),
            version_loading: true,
            version_error: None,
            prompt_preview: String::new(),
            build_running: false,
            build_logs: Vec::new(),
            status: "버전 목록을 불러오는 중입니다.".to_owned(),
            output_path: None,
            tx,
            rx,
        };
        app.refresh_versions();
        app.refresh_prompt();
        app
    }

    fn refresh_versions(&mut self) {
        self.version_loading = true;
        self.version_error = None;
        self.status = self.language.text("마인크래프트 버전 목록을 불러오는 중입니다.", "Loading Minecraft versions.").to_owned();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = (|| -> Result<VersionManifest, String> {
                let response = reqwest::blocking::Client::builder()
                    .user_agent("ModForge/0.1.0")
                    .build()
                    .map_err(|e| e.to_string())?
                    .get(MANIFEST_URL)
                    .send()
                    .map_err(|e| format!("Version list download failed: {e}"))?
                    .error_for_status()
                    .map_err(|e| e.to_string())?;
                response.json::<VersionManifest>().map_err(|e| format!("Version list parse failed: {e}"))
            })();
            let _ = tx.send(AppMessage::Versions(result));
        });
    }

    fn refresh_prompt(&mut self) {
        let version = if self.selected_version.trim().is_empty() {
            self.language.text("선택한 버전", "selected version")
        } else {
            self.selected_version.trim()
        };
        self.prompt_preview = match self.language {
            Language::Korean => format!(
                r#"마인크래프트 Java Edition용 Fabric 모드를 만들어 주세요.

[목표]
- Minecraft 버전: {version}
- 모드 로더: Fabric
- 결과물: Windows에서 Gradle Wrapper로 바로 빌드할 수 있는 완전한 프로젝트 ZIP
- 설명과 사용법은 한국어로 작성
- ModForge가 ZIP을 풀고 gradlew.bat build를 실행해 JAR를 찾을 수 있어야 합니다.

[반드시 지킬 프로젝트 구조]
project/
  settings.gradle
  build.gradle
  gradle.properties
  gradlew
  gradlew.bat
  gradle/wrapper/gradle-wrapper.jar
  gradle/wrapper/gradle-wrapper.properties
  src/main/java/...
  src/main/resources/fabric.mod.json

[호환성 확인 — 추측 금지]
1. 대상 버전 {version}에 실제로 존재하고 서로 호환되는 Minecraft, Fabric Loader, Fabric API, Fabric Loom, Gradle 버전을 사용하세요.
2. 버전 번호를 추측하거나 존재하지 않는 버전을 만들지 마세요. Fabric 공식 개발 버전표와 Maven 저장소에서 실제 게시 여부를 확인하세요.
3. Fabric API가 필요하지 않은 모드라면 불필요한 의존성을 추가하지 마세요. 필요한 경우에만 대상 Minecraft 버전과 정확히 일치하는 Fabric API를 추가하세요.
4. Minecraft 26.1 이상은 비난독화(non-obfuscated) 게임 버전용 Fabric Loom 플러그인 ID인 net.fabricmc.fabric-loom을 사용하세요. Minecraft 1.21.11 이하의 난독화 버전은 net.fabricmc.fabric-loom-remap 등 해당 버전에 맞는 remap 구성을 사용하세요. 서로 다른 세대의 플러그인 ID와 리매핑 설정을 섞지 마세요.
5. **중요: Minecraft 26.1 이상 비난독화 프로젝트에서는 `modImplementation`을 사용하지 마세요.** Fabric Loader, Fabric API 및 일반 의존성은 `implementation`으로 선언하세요. 이 버전 계열의 공식 26.3 예제 프로젝트도 이 방식을 사용합니다. `modImplementation`을 넣으면 `Could not find method modImplementation()` 오류가 발생할 수 있습니다.
6. Minecraft 버전별로 실제 존재하는 클래스, 메서드, 이벤트, 레지스트리, 데이터 형식만 사용하세요. 다른 버전의 예제 코드를 그대로 복사하지 말고 공식 문서와 해당 버전 API를 확인하세요.
7. 사용하려는 API가 제거되었거나 이름·시그니처가 바뀌었다면 이전 API를 억지로 호출하지 말고 해당 버전의 대체 API를 사용하세요.
8. mappings가 필요한 버전에서만 그 버전에 맞는 mappings를 설정하세요. 26.1 이상 비난독화 버전에는 오래된 remapping 설정을 임의로 추가하지 마세요.

[Java 26 빌드 환경 — 중요]
1. 이 PC의 설치된 개발 환경은 JDK 26입니다. Gradle 실행 JVM과 Java 컴파일 toolchain은 반드시 JDK 26을 사용하세요.
2. build.gradle의 Java toolchain을 JavaLanguageVersion.of(26)으로 설정하세요. Java 25 toolchain을 요청하지 마세요. JDK 26만 설치된 PC에서 Java 25 toolchain을 지정하면 Gradle이 일치하는 JDK를 찾지 못해 빌드가 실패합니다.
3. 컴파일 도구 체인 버전과 결과물의 Java 호환 버전을 혼동하지 마세요. Minecraft {version}이 요구하는 최소 Java 런타임 버전을 공식 자료에서 확인하고, JavaCompile의 options.release를 그 버전으로 설정하세요.
4. Minecraft 26.3을 대상으로 할 때는 JDK 26으로 컴파일하되 options.release = 25로 설정해 Java 25 호환 클래스 파일을 생성하세요. options.release를 26으로 올리지 마세요.
5. 다른 Minecraft 버전을 선택한 경우에도 toolchain은 JDK 26을 사용하고, options.release만 해당 Minecraft 버전의 공식 최소 Java 런타임 버전에 맞추세요. 대상 버전에서 사용할 수 없는 최신 Java API를 코드에서 호출하지 마세요.
6. JDK 26으로 Gradle을 실행할 수 있도록 Gradle Wrapper는 Gradle 9.4.0 이상을 사용하세요. Minecraft 26.3 프로젝트는 Fabric 권장 사항과 호환되는 Gradle 9.6.0 이상을 우선 사용하세요. 단, 선택한 Loom 버전과 실제 호환되는지 확인하세요.
7. Gradle toolchain 자동 다운로드에 의존하지 마세요. 이 PC에 설치된 JDK 26으로 빌드할 수 있도록 설정하세요.
8. Java 설정은 build.gradle에 한 번만 정의하고, toolchain 버전과 options.release를 서로 다르게 명시해 목적을 분리하세요. toolchain=26, release=25 같은 구성이 의도된 것입니다.

[Gradle 및 빌드 안정성]
1. gradle.properties에 반드시 minecraft_version={version}을 넣고, build.gradle은 이 값을 읽어야 합니다. Minecraft 버전을 여러 파일에 중복 하드코딩하지 마세요.
2. 의존성 버전은 gradle.properties에 모아 관리하고, settings.gradle에 Fabric Maven, Gradle Plugin Portal, Maven Central 등 필요한 저장소를 올바르게 선언하세요.
3. Gradle Wrapper 파일 4종을 빠짐없이 포함하고, gradle-wrapper.properties의 distributionUrl이 실제 배포되는 Gradle 버전을 가리키게 하세요.
4. gradlew.bat는 공백이 포함된 Windows 경로에서도 작동해야 합니다. 경로 인용부호와 마지막 역슬래시 때문에 Java 인자가 깨지지 않도록 하세요.
5. Windows 명령은 gradlew.bat clean build --no-daemon이며, 프로젝트 루트에서 실행되어야 합니다.
6. Java 소스, 리소스, 설정 파일을 ZIP에 모두 포함하세요. 빈 파일, 가짜 구현, TODO만 있는 메서드, 누락된 파일을 만들지 마세요.
7. ZIP 최상위 폴더가 한 겹 더 있더라도 프로젝트 루트에서 Gradle Wrapper를 찾을 수 있도록 일관된 구조를 사용하세요.
8. 파일 인코딩은 UTF-8로 설정하고, Gradle 로그와 리소스의 한글이 깨지지 않게 하세요.
9. 가능하면 실제로 clean build를 실행해 오류를 고친 다음 ZIP을 제출하세요. 실행하지 못했다면 빌드 성공이라고 주장하지 말고, 검증하지 못한 항목을 명확히 적으세요.
10. 빌드 성공 후 build/libs에서 sources, javadoc, dev용이 아닌 배포용 JAR가 생성됐는지 확인하세요.

[모드 설계 안정성]
1. 클라이언트 전용 코드와 서버/공통 코드를 분리하세요. 공통 코드에서 MinecraftClient 등 클라이언트 전용 클래스를 직접 참조하지 마세요.
2. 전용 서버에서도 크래시 없이 로드되도록 환경별 entrypoint와 의존성을 정확히 설정하세요.
3. 월드가 로드되지 않았거나 플레이어가 없거나 대상 객체가 사라진 상황을 고려해 null 및 상태 검사를 하세요.
4. 게임 월드와 엔티티를 변경하는 코드는 Minecraft가 요구하는 메인 스레드에서 실행하세요. 무거운 파일 작업이나 계산을 매 틱마다 수행하지 마세요.
5. Mixin은 Fabric API 이벤트로 해결할 수 없는 경우에만 최소한으로 사용하세요. 대상 클래스·메서드·descriptor·injection point가 해당 버전에서 실제로 존재하는지 확인하고, 불필요한 @Overwrite는 피하세요.
6. 설정 파일은 사용자 폴더의 Fabric config 경로를 사용하고, 파일이 없거나 손상된 경우 기본 설정으로 복구할 수 있게 하세요. PC의 절대 경로를 하드코딩하지 마세요.
7. 서버 동기화가 필요한 기능은 클라이언트에서만 값을 바꾸지 말고 서버 권한과 패킷 검증을 고려하세요. 필요 없는 네트워크 코드는 만들지 마세요.
8. 로그는 로거를 사용하고, 반복적인 틱 로그나 민감한 파일 경로를 무분별하게 출력하지 마세요.

[fabric.mod.json 검증]
1. mod id는 소문자 영문, 숫자, 밑줄만 사용하고 Java package 및 리소스 경로와 일치시켜 주세요.
2. 실제 구현된 entrypoint만 등록하고, 존재하지 않는 클래스나 mixin config를 참조하지 마세요.
3. minecraft, fabricloader, fabric-api 등 의존성의 버전 범위를 대상 버전에 맞게 정확히 선언하세요.
4. client 전용 모드인지 양쪽 환경 지원 모드인지에 맞춰 environment를 설정하세요.

[최종 제출 전 체크리스트]
- 선택한 Minecraft 버전과 모든 의존성 버전이 서로 호환되는가?
- Gradle 9.4 이상이 JDK 26에서 실행되는가?
- Java toolchain은 26이고 options.release는 대상 게임의 최소 Java 버전인가?
- Minecraft 26.3이라면 toolchain=26, options.release=25인가?
- Windows 경로에 공백이 있어도 gradlew.bat가 실행되는가?
- 클라이언트와 전용 서버에서 잘못된 클래스 참조가 없는가?
- fabric.mod.json, mixin 설정, entrypoint가 실제 파일과 일치하는가?
- clean build 후 build/libs에 배포용 JAR가 생성되는가?

[참고할 공식 자료]
- Fabric 버전표: https://fabricmc.net/develop/
- Fabric Loom 문서: https://docs.fabricmc.net/develop/loom/
- Fabric 버전 이식 가이드: https://docs.fabricmc.net/develop/porting/
- Gradle Java 호환성: https://docs.gradle.org/current/userguide/compatibility.html
- Gradle Java toolchain: https://docs.gradle.org/current/userguide/toolchains.html

[모드 기능]
여기에 원하는 모드 기능을 구체적으로 작성하세요.

완성된 프로젝트 전체를 하나의 ZIP으로 제공해 주세요. Java 파일 몇 개만 제공하지 말고, 빌드 가능한 프로젝트 전체를 만들어 주세요. ZIP을 제출할 때 사용한 Minecraft/Fabric/Gradle/Java 버전과 실제 빌드 테스트 여부도 함께 알려 주세요."#,
            ),
            Language::English => format!(
                r#"Create a Minecraft Java Edition Fabric mod.

[Target]
- Minecraft version: {version}
- Mod loader: Fabric
- Deliverable: a complete project ZIP that ModForge can extract and build with gradlew.bat build on Windows
- Write clear English documentation

[Required project structure]
project/
  settings.gradle
  build.gradle
  gradle.properties
  gradlew
  gradlew.bat
  gradle/wrapper/gradle-wrapper.jar
  gradle/wrapper/gradle-wrapper.properties
  src/main/java/...
  src/main/resources/fabric.mod.json

[Compatibility verification — do not guess]
1. Use Minecraft, Fabric Loader, Fabric API, Fabric Loom, and Gradle versions that actually exist and are mutually compatible with {version}.
2. Never invent version numbers. Verify publication and compatibility using the official Fabric Develop page and Maven repositories.
3. Do not add Fabric API if the mod does not need it. If needed, use the API build published for the exact target Minecraft version.
4. For Minecraft 26.1 and newer, use the non-obfuscated Loom plugin ID net.fabricmc.fabric-loom. For obfuscated versions up to Minecraft 1.21.11, use the appropriate remapping plugin such as net.fabricmc.fabric-loom-remap. Never mix plugin generations or remapping configurations.
5. **Important: Do NOT use `modImplementation` in non-obfuscated Minecraft 26.1+ projects.** Declare Fabric Loader, Fabric API, and ordinary dependencies with `implementation`. The official 26.3 example project uses this configuration. Using `modImplementation` may cause `Could not find method modImplementation()` during Gradle configuration.
6. Only use classes, methods, events, registries, and data formats that exist in the selected Minecraft version. Verify APIs against version-specific official documentation instead of copying code from another version.
7. Replace removed or renamed APIs with the correct API for the selected version.
8. Configure mappings only when required by the selected version. Do not add legacy remapping configuration to non-obfuscated Minecraft 26.1+ projects.

[Java 26 build environment — important]
1. This PC has JDK 26 installed. Use JDK 26 both to run Gradle and as the Java compiler toolchain.
2. Set the build.gradle Java toolchain to JavaLanguageVersion.of(26). Do NOT request a Java 25 toolchain. If only JDK 26 is installed, requesting toolchain 25 makes Gradle fail to find a matching JDK.
3. Do not confuse the compiler toolchain version with the bytecode compatibility target. Determine the minimum Java runtime required by Minecraft {version} from official documentation, then set JavaCompile options.release to that runtime level.
4. For Minecraft 26.3, compile with JDK 26 but set options.release = 25 so the mod produces Java 25-compatible class files. Do NOT set options.release to 26.
5. For other Minecraft versions, still use JDK 26 as the toolchain and set options.release to the official minimum Java runtime version for that game version. Do not call Java APIs unavailable at the target release.
6. Use Gradle 9.4.0 or newer to run Gradle on JDK 26. For Minecraft 26.3, prefer Gradle 9.6.0 or newer where supported by the selected Loom version.
7. Do not rely on automatic JDK toolchain downloads. Build using the JDK 26 already installed on this PC.
8. Define Java settings once in build.gradle. The toolchain and release target serve different purposes; toolchain=26 and release=25 is intentional for Minecraft 26.3.

[Gradle and build reliability]
1. Put minecraft_version={version} in gradle.properties and read it from build.gradle. Do not hardcode separate Minecraft versions in multiple files.
2. Centralize dependency versions in gradle.properties. Declare the required Fabric Maven, Gradle Plugin Portal, and Maven Central repositories in settings.gradle.
3. Include every Gradle Wrapper file. Ensure gradle-wrapper.properties points to a real Gradle distribution compatible with JDK 26 and the chosen Loom version.
4. Ensure gradlew.bat works from Windows paths containing spaces. Quote paths correctly and avoid trailing-backslash quoting bugs that corrupt Java arguments.
5. The Windows build command is gradlew.bat clean build --no-daemon, executed from the project root.
6. Include every Java source, resource, and configuration file. Do not use empty files, fake implementations, TODO-only methods, or missing files.
7. Use one consistent project root so ModForge can locate the Gradle Wrapper even if the ZIP contains a top-level folder.
8. Use UTF-8 for source files and resources.
9. Run clean build and fix errors before submitting whenever possible. If you cannot run the build, do not claim it succeeded; clearly list what was not verified.
10. After a successful build, verify that build/libs contains the distributable JAR, not a sources, javadoc, or dev JAR.

[Mod design reliability]
1. Separate client-only code from common/server code. Never reference client-only classes such as MinecraftClient from common code.
2. Ensure the mod loads on a dedicated server when its design claims server support. Configure environment-specific entrypoints and dependencies correctly.
3. Handle missing players, unloaded worlds, removed entities, and unavailable game state safely.
4. Perform world and entity mutations on the required Minecraft main thread. Do not perform expensive file I/O or heavy work every tick.
5. Use Mixin only when Fabric API events cannot solve the problem. Verify target classes, methods, descriptors, and injection points for this exact game version. Avoid unnecessary @Overwrite.
6. Store configuration under Fabric's user config directory. Recover from missing or malformed config files with safe defaults. Never hardcode an absolute PC path.
7. For synchronized features, respect server authority and validate packets. Do not add networking when it is not needed.
8. Use a logger. Avoid repetitive per-tick logs and unnecessary disclosure of local file paths.

[fabric.mod.json validation]
1. Use a lowercase mod ID with only English letters, digits, and underscores. Keep it consistent with Java packages and resource paths.
2. Register only implemented entrypoints. Do not reference missing classes or mixin configuration files.
3. Declare accurate dependency versions or ranges for minecraft, fabricloader, and fabric-api.
4. Set environment according to whether the mod is client-only or supports both sides.

[Final verification checklist]
- Are the selected Minecraft and dependency versions mutually compatible?
- Can the selected Gradle Wrapper run on JDK 26?
- Is the Java toolchain 26 and is options.release the target game's minimum Java runtime version?
- For Minecraft 26.3, are toolchain=26 and options.release=25?
- Does gradlew.bat work from a Windows path containing spaces?
- Are client-only classes kept out of common/server code?
- Do fabric.mod.json, mixin configs, entrypoints, and actual files match?
- Does clean build create the distributable JAR under build/libs?

[Official references]
- Fabric version table: https://fabricmc.net/develop/
- Fabric Loom documentation: https://docs.fabricmc.net/develop/loom/
- Fabric porting guide: https://docs.fabricmc.net/develop/porting/
- Gradle Java compatibility: https://docs.gradle.org/current/userguide/compatibility.html
- Gradle Java toolchains: https://docs.gradle.org/current/userguide/toolchains.html

[Mod features]
Describe the desired mod features here.

Return the entire project as one ZIP. Do not return only a few Java files. Along with the ZIP, state the Minecraft/Fabric/Gradle/Java versions used and whether the build was actually tested."#,
            ),
        };
    }

    fn pick_zip(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("ZIP archive", &["zip"])
            .pick_file()
        {
            self.zip_path = Some(path);
            self.build_logs.clear();
            self.status = self.language.text("ZIP 파일을 선택했습니다.", "ZIP file selected.").to_owned();
        }
    }

    fn copy_prompt(&mut self) {
        match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(self.prompt_preview.clone())) {
            Ok(()) => self.status = self.language.text("AI 프롬프트를 클립보드에 복사했습니다.", "AI prompt copied to clipboard.").to_owned(),
            Err(e) => self.status = format!("{}: {e}", self.language.text("클립보드 복사 실패", "Clipboard copy failed")),
        }
    }

    fn start_build(&mut self) {
        let Some(zip_path) = self.zip_path.clone() else {
            self.status = self.language.text("먼저 AI가 만든 ZIP 파일을 선택하세요.", "Select the ZIP created by your AI first.").to_owned();
            return;
        };
        if self.selected_version.trim().is_empty() {
            self.status = self.language.text("마인크래프트 버전을 선택하세요.", "Select a Minecraft version.").to_owned();
            return;
        }
        self.build_running = true;
        self.build_logs.clear();
        self.output_path = None;
        self.status = self.language.text("컴파일을 시작했습니다.", "Build started.").to_owned();
        let version = self.selected_version.trim().to_owned();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = build_from_zip(&zip_path, &version, &tx);
            let _ = tx.send(AppMessage::BuildFinished(result));
        });
    }

    fn handle_messages(&mut self) {
        while let Ok(message) = self.rx.try_recv() {
            match message {
                AppMessage::Versions(result) => {
                    self.version_loading = false;
                    match result {
                        Ok(manifest) => {
                            self.latest_release = manifest.latest.release.clone();
                            self.latest_snapshot = manifest.latest.snapshot.clone();
                            self.versions = manifest.versions;
                            if self.selected_version.is_empty() {
                                self.selected_version = self.latest_release.clone();
                                self.refresh_prompt();
                            }
                            self.status = self.language.text("버전 목록을 불러왔습니다.", "Minecraft version list loaded.").to_owned();
                        }
                        Err(error) => {
                            self.version_error = Some(error.clone());
                            self.status = format!("{}: {error}", self.language.text("버전 목록을 불러오지 못했습니다", "Could not load version list"));
                        }
                    }
                }
                AppMessage::Log(line) => self.build_logs.push(line),
                AppMessage::BuildFinished(result) => {
                    self.build_running = false;
                    match result {
                        Ok(path) => {
                            self.output_path = Some(path.clone());
                            self.status = format!("{}: {}", self.language.text("빌드 완료", "Build complete"), path.display());
                            self.build_logs.push(self.status.clone());
                        }
                        Err(error) => {
                            self.status = self.language.text("빌드에 실패했습니다. 로그를 확인하세요.", "Build failed. Check the log.").to_owned();
                            self.build_logs.push(error);
                        }
                    }
                }
            }
        }
    }

    fn draw_header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("ModForge");
            ui.label(egui::RichText::new("AI ZIP → JAR").color(egui::Color32::from_rgb(80, 150, 220)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = match self.language { Language::Korean => "한국어", Language::English => "English" };
                egui::ComboBox::from_id_salt("language_select")
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        if ui.selectable_value(&mut self.language, Language::Korean, "한국어").changed() { self.refresh_prompt(); }
                        if ui.selectable_value(&mut self.language, Language::English, "English").changed() { self.refresh_prompt(); }
                    });
            });
        });
        ui.label(self.language.text(
            "AI가 만든 모드 프로젝트 ZIP을 선택하고 JAR 파일로 빌드하세요.",
            "Select an AI-generated mod project ZIP and build it into a JAR.",
        ));
        ui.separator();
    }
}

impl eframe::App for ModForgeApp {
    // eframe 0.34+ separates non-UI updates from UI rendering.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_messages();
        if self.build_running || self.version_loading {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            self.draw_header(ui);

            ui.columns(2, |columns| {
                let (left_columns, right_columns) = columns.split_at_mut(1);
                let left = &mut left_columns[0];
                left.heading(self.language.text("1. 마인크래프트 버전", "1. Minecraft version"));
                left.horizontal(|ui| {
                    ui.label(self.language.text("버전", "Version"));
                    ui.text_edit_singleline(&mut self.version_search);
                    if ui.button(self.language.text("새로고침", "Refresh")).clicked() { self.refresh_versions(); }
                });
                let available: Vec<String> = self.versions.iter()
                    .filter(|v| v.kind == "release" || (self.show_snapshots && v.kind == "snapshot"))
                    .filter(|v| self.version_search.is_empty() || v.id.contains(&self.version_search))
                    .map(|v| v.id.clone()).collect();
                egui::ComboBox::from_id_salt("minecraft_version")
                    .selected_text(if self.selected_version.is_empty() { self.language.text("버전 불러오는 중...", "Loading versions...").to_owned() } else { self.selected_version.clone() })
                    .width(210.0)
                    .show_ui(left, |ui| {
                        for version in available.iter().take(400) {
                            if ui.selectable_value(&mut self.selected_version, version.clone(), version).changed() {
                                self.refresh_prompt();
                            }
                        }
                    });
                left.checkbox(&mut self.show_snapshots, self.language.text("스냅샷 버전도 표시", "Show snapshots"));
                if !self.latest_release.is_empty() {
                    left.label(format!("{}: {}", self.language.text("최신 정식 버전", "Latest release"), self.latest_release));
                }
                if self.show_snapshots && !self.latest_snapshot.is_empty() {
                    left.label(format!("{}: {}", self.language.text("최신 스냅샷", "Latest snapshot"), self.latest_snapshot));
                }
                if self.version_loading { left.spinner(); }
                if let Some(error) = &self.version_error {
                    left.colored_label(egui::Color32::LIGHT_RED, error);
                }

                left.add_space(10.0);
                left.separator();
                left.heading(self.language.text("2. AI가 만든 ZIP", "2. AI-generated ZIP"));
                if left.button(self.language.text("ZIP 파일 선택", "Choose ZIP file")).clicked() { self.pick_zip(); }
                if let Some(path) = &self.zip_path {
                    left.label(egui::RichText::new(path.display().to_string()).small());
                } else {
                    left.label(self.language.text("선택된 파일이 없습니다.", "No file selected."));
                }

                left.add_space(10.0);
                left.separator();
                left.heading(self.language.text("3. 빌드", "3. Build"));
                left.label(self.language.text(
                    "ZIP에는 Gradle Wrapper와 gradle.properties가 포함되어야 합니다.",
                    "The ZIP must include the Gradle Wrapper and gradle.properties.",
                ));
                left.label(self.language.text(
                    "현재 첫 버전은 Fabric 프로젝트를 지원합니다.",
                    "The initial release supports Fabric projects.",
                ));
                left.colored_label(egui::Color32::from_rgb(190, 125, 35), self.language.text(
                    "주의: Gradle 빌드 스크립트는 PC에서 코드를 실행할 수 있습니다. 신뢰하는 ZIP만 빌드하세요.",
                    "Warning: Gradle build scripts can execute code on your PC. Build ZIPs only from sources you trust.",
                ));
                let build_button = egui::Button::new(self.language.text("컴파일하고 JAR 만들기", "Build JAR"))
                    .min_size(egui::vec2(210.0, 40.0));
                if left.add_enabled(!self.build_running, build_button).clicked() { self.start_build(); }
                if self.build_running { left.spinner(); }
                left.add_space(8.0);
                left.label(egui::RichText::new(&self.status).size(12.0));
                if let Some(path) = &self.output_path {
                    left.label(format!("JAR: {}", path.display()));
                }

                let right = &mut right_columns[0];
                right.heading(self.language.text("AI 프롬프트 도우미", "AI prompt helper"));
                right.label(self.language.text(
                    "아래 내용을 복사해 AI에게 붙여 넣고, 원하는 모드 기능을 작성하세요.",
                    "Copy this prompt into your AI chat and describe the mod you want.",
                ));
                right.add_space(4.0);
                egui::ScrollArea::vertical().id_salt("prompt_scroll").max_height(330.0).show(right, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut self.prompt_preview)
                        .desired_rows(19)
                        .code_editor()
                        .desired_width(f32::INFINITY));
                });
                if right.button(self.language.text("프롬프트 복사", "Copy prompt")).clicked() { self.copy_prompt(); }
                right.separator();
                right.heading(self.language.text("빌드 로그", "Build log"));
                egui::ScrollArea::vertical().id_salt("build_log").max_height(170.0).stick_to_bottom(true).show(right, |ui| {
                    if self.build_logs.is_empty() {
                        ui.weak(self.language.text("아직 로그가 없습니다.", "No build log yet."));
                    } else {
                        for line in &self.build_logs {
                            ui.label(egui::RichText::new(line).monospace().size(11.0));
                        }
                    }
                });
            });
        });
    }
}

fn build_from_zip(zip_path: &Path, minecraft_version: &str, tx: &Sender<AppMessage>) -> Result<PathBuf, String> {
    send_log(tx, format!("Opening ZIP: {}", zip_path.display()));
    let temp = tempfile::tempdir().map_err(|e| format!("Temporary directory error: {e}"))?;
    extract_zip_safely(zip_path, temp.path())?;
    let root = find_project_root(temp.path()).ok_or_else(|| "Could not find a project root containing gradlew.bat and gradle.properties. Use the AI prompt helper to create the required ZIP layout.".to_owned())?;
    update_minecraft_version(&root.join("gradle.properties"), minecraft_version)?;
    normalize_non_obfuscated_loom_dependencies(&root, minecraft_version, tx)?;
    send_log(tx, format!("Project directory: {}", root.display()));
    send_log(tx, format!("Minecraft version set to {minecraft_version}"));
    send_log(tx, "Running Gradle: gradlew.bat build --no-daemon".to_owned());

    let mut command = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", "gradlew.bat", "build", "--no-daemon"]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["gradlew", "build", "--no-daemon"]);
        c
    };
    let mut child = command.current_dir(&root)
        .stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().map_err(|e| format!("Could not start Gradle. Check that Java is installed. Details: {e}"))?;

    if let Some(stdout) = child.stdout.take() {
        let tx_out = tx.clone();
        thread::spawn(move || stream_lines(stdout, tx_out));
    }
    if let Some(stderr) = child.stderr.take() {
        let tx_err = tx.clone();
        thread::spawn(move || stream_lines(stderr, tx_err));
    }
    let status = child.wait().map_err(|e| format!("Gradle process error: {e}"))?;
    if !status.success() {
        return Err(format!("Gradle build failed with exit code: {:?}. Review the Gradle log above.", status.code()));
    }
    send_log(tx, "Gradle build completed. Searching for the output JAR...".to_owned());
    let jar = find_output_jar(&root.join("build").join("libs"))
        .ok_or_else(|| "Gradle finished, but no distributable JAR was found in build/libs.".to_owned())?;
    let parent = zip_path.parent().unwrap_or_else(|| Path::new("."));
    let output_dir = parent.join("ModForge-output");
    fs::create_dir_all(&output_dir).map_err(|e| format!("Cannot create output folder: {e}"))?;
    let output_path = output_dir.join(jar.file_name().ok_or("Invalid JAR file name")?);
    fs::copy(&jar, &output_path).map_err(|e| format!("Cannot copy final JAR: {e}"))?;
    Ok(output_path)
}

fn normalize_non_obfuscated_loom_dependencies(
    root: &Path,
    minecraft_version: &str,
    tx: &Sender<AppMessage>,
) -> Result<(), String> {
    // Minecraft 26.1+ uses the non-obfuscated Loom setup. The official
    // 26.3 Fabric example declares Loader/API dependencies with
    // `implementation`, not the older `modImplementation` configuration.
    if !is_non_obfuscated_minecraft_version(minecraft_version) {
        return Ok(());
    }

    for file_name in ["build.gradle", "build.gradle.kts"] {
        let path = root.join(file_name);
        if !path.is_file() {
            continue;
        }

        let original = fs::read_to_string(&path)
            .map_err(|e| format!("Cannot read {file_name}: {e}"))?;
        let updated = original.replace("modImplementation", "implementation");
        if updated != original {
            fs::write(&path, updated)
                .map_err(|e| format!("Cannot update {file_name}: {e}"))?;
            send_log(
                tx,
                format!(
                    "Compatibility fix: replaced modImplementation with implementation in {file_name} for Minecraft {minecraft_version}."
                ),
            );
        }
    }

    Ok(())
}

fn is_non_obfuscated_minecraft_version(version: &str) -> bool {
    let mut parts = version.split('.');
    let Some(major) = parts.next().and_then(|part| part.parse::<u32>().ok()) else {
        return false;
    };
    let minor = parts.next().and_then(|part| {
        let digits: String = part.chars().take_while(|ch| ch.is_ascii_digit()).collect();
        digits.parse::<u32>().ok()
    }).unwrap_or(0);

    major > 26 || (major == 26 && minor >= 1)
}

fn send_log(tx: &Sender<AppMessage>, text: String) {
    let _ = tx.send(AppMessage::Log(text));
}

fn stream_lines<R: Read>(reader: R, tx: Sender<AppMessage>) {
    let mut reader = BufReader::new(reader);
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        match reader.read_until(b'\n', &mut bytes) {
            Ok(0) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&bytes).trim_end().to_owned();
                if !line.is_empty() { let _ = tx.send(AppMessage::Log(line)); }
            }
            Err(error) => {
                let _ = tx.send(AppMessage::Log(format!("Log read error: {error}")));
                break;
            }
        }
    }
}

fn extract_zip_safely(zip_path: &Path, destination: &Path) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| format!("Cannot open ZIP: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Invalid ZIP: {e}"))?;
    if archive.len() > 50_000 { return Err("ZIP contains too many entries (limit: 50,000).".to_owned()); }
    let mut total_size: u64 = 0;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| format!("ZIP entry error: {e}"))?;
        total_size = total_size.saturating_add(entry.size());
        if total_size > 1_500_000_000 { return Err("ZIP is too large to extract (limit: 1.5 GB).".to_owned()); }
        let Some(relative) = entry.enclosed_name().map(PathBuf::from) else {
            return Err("ZIP contains an unsafe path. Extraction was stopped.".to_owned());
        };
        let output = destination.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&output).map_err(|e| format!("Cannot create directory: {e}"))?;
        } else {
            if let Some(parent) = output.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
            let mut out = File::create(&output).map_err(|e| format!("Cannot create extracted file: {e}"))?;
            std::io::copy(&mut entry, &mut out).map_err(|e| format!("Cannot extract ZIP entry: {e}"))?;
        }
    }
    Ok(())
}

fn find_project_root(base: &Path) -> Option<PathBuf> {
    if has_project_files(base) { return Some(base.to_path_buf()); }
    let mut stack = vec![(base.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        if depth >= 4 { continue; }
        let entries = fs::read_dir(&dir).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if has_project_files(&path) { return Some(path); }
                stack.push((path, depth + 1));
            }
        }
    }
    None
}

fn has_project_files(root: &Path) -> bool {
    root.join("gradle.properties").is_file()
        && (root.join("gradlew.bat").is_file() || root.join("gradlew").is_file())
        && (root.join("build.gradle").is_file() || root.join("build.gradle.kts").is_file())
}

fn update_minecraft_version(properties_path: &Path, version: &str) -> Result<(), String> {
    let contents = fs::read_to_string(properties_path).map_err(|e| format!("Cannot read gradle.properties: {e}"))?;
    let mut found = false;
    let updated: Vec<String> = contents.lines().map(|line| {
        let trimmed = line.trim_start();
        if !trimmed.starts_with('#') && (trimmed.starts_with("minecraft_version=") || trimmed.starts_with("minecraft_version =") || trimmed.starts_with("minecraft_version:")) {
            found = true;
            format!("minecraft_version={version}")
        } else {
            line.to_owned()
        }
    }).collect();
    if !found {
        return Err("gradle.properties is missing the required minecraft_version=... property. Ask your AI to follow the ModForge prompt template.".to_owned());
    }
    fs::write(properties_path, updated.join("\n") + "\n").map_err(|e| format!("Cannot update Minecraft version: {e}"))
}

fn find_output_jar(libs: &Path) -> Option<PathBuf> {
    let mut jars = Vec::new();
    let entries = fs::read_dir(libs).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("jar")) {
            let name = path.file_name()?.to_string_lossy().to_lowercase();
            if !name.contains("sources") && !name.contains("javadoc") && !name.contains("-dev") {
                jars.push(path);
            }
        }
    }
    jars.sort();
    jars.into_iter().next()
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1040.0, 760.0])
            .with_min_inner_size([820.0, 620.0]),
        // Uses fonts installed by the operating system for CJK glyph fallback.
        // On Korean Windows installations this normally resolves through Malgun Gothic.
        system_font_fallback: true,
        ..Default::default()
    };
    eframe::run_native(
        "ModForge - Minecraft Mod Builder",
        options,
        Box::new(|cc| Ok(Box::new(ModForgeApp::new(cc)))),
    )
}
