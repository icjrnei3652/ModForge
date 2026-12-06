use eframe::egui;
use serde::Deserialize;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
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
        let template = match self.language {
            Language::Korean => PROMPT_KO,
            Language::English => PROMPT_EN,
        };
        self.prompt_preview = template.replace("{version}", version);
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
    let previous_version = update_minecraft_version(&root.join("gradle.properties"), minecraft_version)?;
    send_log(tx, format!("Project directory: {}", root.display()));
    send_log(tx, format!("Minecraft version set to {minecraft_version}"));
    log_version_override(previous_version.as_deref(), minecraft_version, tx);

    // Read-only inspection of the build script. Nothing is rewritten here.
    let inspection = inspect_loom(&root);
    log_loom_diagnosis(&inspection, minecraft_version, tx);

    let mut outcome = run_gradle(&root, tx)?;

    // `modImplementation` handling: the configuration is provided by Fabric Loom,
    // so it is never removed up front. Only when Gradle itself reports it as
    // missing do we work out why, and a build script is changed only when the
    // cause is known and safe to fix.
    if !outcome.success && outcome.reports_missing_mod_implementation() {
        let (fixable, explanation) = diagnose_missing_mod_implementation(&inspection, minecraft_version);
        send_log(tx, format!("Diagnosis: {explanation}"));
        if fixable {
            let changed = replace_mod_implementation(&root)?;
            if changed > 0 {
                send_log(
                    tx,
                    format!(
                        "Compatibility fix: replaced modImplementation with implementation in {changed} build script(s) for Minecraft {minecraft_version}. Retrying the build once."
                    ),
                );
                outcome = run_gradle(&root, tx)?;
            }
        }
    }

    if !outcome.success {
        return Err(format!("Gradle build failed with exit code: {:?}. Review the Gradle log above.", outcome.code));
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

struct GradleOutcome {
    success: bool,
    code: Option<i32>,
    log: Vec<String>,
}

impl GradleOutcome {
    fn reports_missing_mod_implementation(&self) -> bool {
        self.log.iter().any(|line| {
            line.contains("Could not find method modImplementation")
                || line.contains("Unresolved reference: modImplementation")
        })
    }
}

fn run_gradle(root: &Path, tx: &Sender<AppMessage>) -> Result<GradleOutcome, String> {
    send_log(tx, "Running Gradle: gradlew.bat clean build --no-daemon".to_owned());
    let mut command = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", "gradlew.bat", "clean", "build", "--no-daemon"]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["gradlew", "clean", "build", "--no-daemon"]);
        c
    };
    let mut child = command.current_dir(root)
        .stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().map_err(|e| format!("Could not start Gradle. Check that Java is installed. Details: {e}"))?;

    // Every log line is both shown in the UI and kept so the real failure cause
    // can be identified afterwards.
    let sink: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let mut readers = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let tx_out = tx.clone();
        let sink_out = Arc::clone(&sink);
        readers.push(thread::spawn(move || stream_lines(stdout, tx_out, sink_out)));
    }
    if let Some(stderr) = child.stderr.take() {
        let tx_err = tx.clone();
        let sink_err = Arc::clone(&sink);
        readers.push(thread::spawn(move || stream_lines(stderr, tx_err, sink_err)));
    }
    let status = child.wait().map_err(|e| format!("Gradle process error: {e}"))?;
    // Wait for the readers so no trailing log lines are lost.
    for reader in readers {
        let _ = reader.join();
    }
    let log = match sink.lock() {
        Ok(guard) => guard.clone(),
        Err(_) => Vec::new(),
    };
    Ok(GradleOutcome { success: status.success(), code: status.code(), log })
}

#[derive(Debug, Default, Clone, Copy)]
struct LoomInspection {
    /// `net.fabricmc.fabric-loom` (non-obfuscated, Minecraft 26.1+)
    non_obfuscated_plugin: bool,
    /// `net.fabricmc.fabric-loom-remap`
    remap_plugin: bool,
    /// legacy `fabric-loom`
    legacy_plugin: bool,
    uses_mod_implementation: bool,
}

impl LoomInspection {
    fn any_loom_plugin(&self) -> bool {
        self.non_obfuscated_plugin || self.remap_plugin || self.legacy_plugin
    }
}

const BUILD_SCRIPT_NAMES: [&str; 2] = ["build.gradle", "build.gradle.kts"];

/// Reads the build script (without modifying it) and records which Loom plugin
/// ID is applied and whether `modImplementation` is used.
fn inspect_loom(root: &Path) -> LoomInspection {
    let mut info = LoomInspection::default();
    for name in BUILD_SCRIPT_NAMES {
        let Ok(text) = fs::read_to_string(root.join(name)) else { continue };
        for line in text.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
                continue;
            }
            for quoted in quoted_strings(line) {
                match quoted {
                    "net.fabricmc.fabric-loom" => info.non_obfuscated_plugin = true,
                    "net.fabricmc.fabric-loom-remap" => info.remap_plugin = true,
                    "fabric-loom" => info.legacy_plugin = true,
                    _ => {}
                }
            }
            if contains_word(line, "modImplementation") {
                info.uses_mod_implementation = true;
            }
        }
    }
    info
}

fn log_loom_diagnosis(info: &LoomInspection, minecraft_version: &str, tx: &Sender<AppMessage>) {
    let non_obfuscated = is_non_obfuscated_minecraft_version(minecraft_version);
    if !info.any_loom_plugin() {
        send_log(tx, "Compatibility check: no Fabric Loom plugin ID was found in build.gradle(.kts). It may be applied indirectly (for example through a version catalog); if the build fails, check the plugins block first.".to_owned());
    } else if non_obfuscated && !info.non_obfuscated_plugin {
        send_log(tx, format!("Compatibility warning: Minecraft {minecraft_version} is non-obfuscated and expects the plugin ID net.fabricmc.fabric-loom, but the build script applies a remap/legacy Loom plugin. ModForge does not rewrite plugin IDs; regenerate the project with the AI prompt for this version."));
    } else if !non_obfuscated && info.non_obfuscated_plugin && !info.remap_plugin && !info.legacy_plugin {
        send_log(tx, format!("Compatibility warning: Minecraft {minecraft_version} is an obfuscated version and expects net.fabricmc.fabric-loom-remap, but the build script applies net.fabricmc.fabric-loom. ModForge does not rewrite plugin IDs; regenerate the project with the AI prompt for this version."));
    } else {
        send_log(tx, format!("Compatibility check: the applied Loom plugin matches Minecraft {minecraft_version}."));
    }
    if info.uses_mod_implementation {
        send_log(tx, "Note: build script uses modImplementation. It is a Fabric Loom configuration, so ModForge leaves it unchanged unless Gradle reports it as missing.".to_owned());
    }
}

/// Explains why Gradle could not find `modImplementation` and says whether a
/// safe automatic fix exists. Returns `(fixable, explanation)`.
fn diagnose_missing_mod_implementation(info: &LoomInspection, minecraft_version: &str) -> (bool, String) {
    let non_obfuscated = is_non_obfuscated_minecraft_version(minecraft_version);
    if !info.any_loom_plugin() {
        return (false, "Gradle could not find modImplementation(), and no Fabric Loom plugin was detected in the build script. The cause is most likely the Loom plugin itself (wrong ID, missing version, unresolved repository in settings.gradle, or not applied), not the dependency name. The build script was not modified.".to_owned());
    }
    if non_obfuscated && info.non_obfuscated_plugin && !info.remap_plugin && !info.legacy_plugin {
        return (true, format!("net.fabricmc.fabric-loom is applied for non-obfuscated Minecraft {minecraft_version}, where Fabric Loader and Fabric API are declared with implementation (as in the official example), so modImplementation is not available. Applying the fix."));
    }
    if non_obfuscated {
        return (false, format!("Gradle could not find modImplementation(), and the build script applies a remap/legacy Loom plugin that does not match non-obfuscated Minecraft {minecraft_version}. The plugin generation is wrong; the build script was not modified."));
    }
    (false, format!("Gradle could not find modImplementation() even though a Loom plugin is present for Minecraft {minecraft_version}. Check the Loom plugin version, the plugins block order, and whether the plugin resolved correctly. The build script was not modified."))
}

/// Replaces the standalone word `modImplementation` with `implementation` in the
/// build scripts. Returns how many files were changed.
fn replace_mod_implementation(root: &Path) -> Result<usize, String> {
    let mut changed = 0;
    for name in BUILD_SCRIPT_NAMES {
        let path = root.join(name);
        if !path.is_file() {
            continue;
        }
        let original = fs::read_to_string(&path).map_err(|e| format!("Cannot read {name}: {e}"))?;
        let updated = replace_word(&original, "modImplementation", "implementation");
        if updated != original {
            fs::write(&path, updated).map_err(|e| format!("Cannot update {name}: {e}"))?;
            changed += 1;
        }
    }
    Ok(changed)
}

fn log_version_override(previous: Option<&str>, selected: &str, tx: &Sender<AppMessage>) {
    let Some(previous) = previous else { return };
    if previous == selected {
        return;
    }
    send_log(tx, format!("Note: the ZIP declared minecraft_version={previous}; it was overridden with {selected}. ModForge changes only minecraft_version; Fabric Loader, Fabric API, Loom, and mappings versions in gradle.properties are left as the ZIP defined them."));
    if is_non_obfuscated_minecraft_version(previous) != is_non_obfuscated_minecraft_version(selected) {
        send_log(tx, "Compatibility warning: the ZIP was made for a different Loom generation (obfuscated vs non-obfuscated) than the selected Minecraft version. The build will most likely fail; generate the project again with the AI prompt for the selected version.".to_owned());
    }
}

fn is_identifier_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// Replaces `word` only where it is not part of a longer identifier.
fn replace_word(text: &str, word: &str, replacement: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    let mut previous: Option<char> = None;
    while let Some(pos) = rest.find(word) {
        let before = rest[..pos].chars().next_back().or(previous);
        let after = rest[pos + word.len()..].chars().next();
        let standalone = !before.is_some_and(is_identifier_char) && !after.is_some_and(is_identifier_char);
        result.push_str(&rest[..pos]);
        result.push_str(if standalone { replacement } else { word });
        previous = word.chars().next_back();
        rest = &rest[pos + word.len()..];
    }
    result.push_str(rest);
    result
}

fn contains_word(text: &str, word: &str) -> bool {
    replace_word(text, word, "").len() != text.len()
}

/// Returns the contents of every '...' or "..." string on one line.
fn quoted_strings(line: &str) -> Vec<&str> {
    let bytes = line.as_bytes();
    let mut result = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let quote = bytes[i];
        if quote == b'"' || quote == b'\'' {
            if let Some(len) = line[i + 1..].find(quote as char) {
                result.push(&line[i + 1..i + 1 + len]);
                i += len + 2;
                continue;
            }
        }
        i += 1;
    }
    result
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

fn stream_lines<R: Read>(reader: R, tx: Sender<AppMessage>, sink: Arc<Mutex<Vec<String>>>) {
    let mut reader = BufReader::new(reader);
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        match reader.read_until(b'\n', &mut bytes) {
            Ok(0) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&bytes).trim_end().to_owned();
                if !line.is_empty() {
                    if let Ok(mut guard) = sink.lock() {
                        if guard.len() < 50_000 { guard.push(line.clone()); }
                    }
                    let _ = tx.send(AppMessage::Log(line));
                }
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

/// Sets `minecraft_version` in gradle.properties and returns the value the ZIP
/// originally declared.
fn update_minecraft_version(properties_path: &Path, version: &str) -> Result<Option<String>, String> {
    let contents = fs::read_to_string(properties_path).map_err(|e| format!("Cannot read gradle.properties: {e}"))?;
    let mut found = false;
    let mut previous: Option<String> = None;
    let updated: Vec<String> = contents.lines().map(|line| {
        let trimmed = line.trim_start();
        if !trimmed.starts_with('#') && (trimmed.starts_with("minecraft_version=") || trimmed.starts_with("minecraft_version =") || trimmed.starts_with("minecraft_version:")) {
            if !found {
                previous = trimmed
                    .split_once(|ch: char| ch == '=' || ch == ':')
                    .map(|(_, value)| value.trim().to_owned());
            }
            found = true;
            format!("minecraft_version={version}")
        } else {
            line.to_owned()
        }
    }).collect();
    if !found {
        return Err("gradle.properties is missing the required minecraft_version=... property. Ask your AI to follow the ModForge prompt template.".to_owned());
    }
    fs::write(properties_path, updated.join("\n") + "\n").map_err(|e| format!("Cannot update Minecraft version: {e}"))?;
    Ok(previous)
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

// ---------------------------------------------------------------------------
// AI prompt templates (v3). `{version}` is replaced with the selected
// Minecraft version. These are embedded so no external .txt file is needed.
// ---------------------------------------------------------------------------

const PROMPT_KO: &str = r##"마인크래프트 Java Edition용 Fabric 모드를 만들어 주세요.

[목표]
- Minecraft 버전: {version}
- 모드 로더: Fabric
- 결과물: Windows에서 Gradle Wrapper로 빌드 가능한 완전한 프로젝트 ZIP
- 설명과 사용법은 한국어로 작성
- ModForge가 ZIP을 풀고 gradlew.bat clean build --no-daemon을 실행해 배포용 JAR를 찾아야 합니다.

[필수 프로젝트 구조]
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
1. 선택한 Minecraft 버전에 실제 게시된 Fabric Loader, Fabric Loom, Gradle 및 필요한 Fabric API 버전만 사용하세요.
2. Fabric 공식 개발 버전표와 Fabric Maven 저장소에서 버전의 존재와 호환성을 확인하세요. 확인하지 못한 버전은 임의로 만들지 말고 확인 불가라고 보고하세요.
3. Fabric API가 필요하지 않으면 추가하지 마세요. 필요한 경우에만 선택한 Minecraft 버전과 정확히 호환되는 API를 사용하세요.
4. Minecraft 26.1 이상은 비난독화(non-obfuscated) 버전입니다. 반드시 `net.fabricmc.fabric-loom` 플러그인 ID를 사용하고 오래된 remap 플러그인 및 mappings 설정을 섞지 마세요.
5. Minecraft 26.1 이상 공식 26.3 예제처럼 Fabric Loader와 Fabric API 의존성은 `implementation`으로 선언하세요.
6. `modImplementation`은 Fabric Loom이 제공하는 모드 의존성 구성입니다. 다른 모드 의존성에 사용할 경우 Loom 플러그인이 실제로 적용되고 해당 구성이 생성되는지 확인하세요. `Could not find method modImplementation()` 오류가 나면 의존성 이름만 무작정 바꾸지 말고 plugins 블록의 Loom 플러그인 ID·버전·적용 여부부터 확인하세요.
7. Minecraft 1.21.11 이하에서는 `net.fabricmc.fabric-loom-remap` 등 해당 버전의 공식 remap 구성을 사용하세요. 26.1+ 설정과 혼합하지 마세요.
8. 해당 Minecraft 버전에 실제 존재하는 클래스, 메서드, 이벤트, 레지스트리, 데이터 형식 및 메서드 시그니처만 사용하세요. 다른 버전의 예제를 그대로 복사하지 마세요.
9. Mixin을 사용한다면 대상 클래스·메서드·descriptor·injection point를 해당 버전의 실제 소스 또는 바이트코드로 확인하세요. 추측한 메서드 이름이나 `require=0`으로 실패를 숨기지 마세요.
10. Fabric 공식 예제 프로젝트의 선택 버전 브랜치와 대조해 Gradle 설정 및 API 사용법을 검증하세요.

[Java 26 빌드 환경 — 중요]
1. 빌드 PC에는 JDK 26만 설치되어 있습니다. Gradle 실행 JVM과 Java toolchain은 JDK 26을 사용해야 합니다.
2. build.gradle의 Java toolchain은 `JavaLanguageVersion.of(26)`으로 설정하세요. Java 25 toolchain을 요청하지 마세요.
3. Minecraft 26.3의 결과물은 JDK 26으로 컴파일하되 `options.release = 25`로 설정해 Java 25 호환 클래스 파일을 생성하세요. toolchain=26과 release=25는 서로 다른 목적입니다.
4. 다른 Minecraft 버전은 공식 최소 Java 런타임 버전을 확인해 `options.release`에 적용하세요. 단, toolchain은 JDK 26으로 유지하고 해당 Java 버전에서 지원되지 않는 API를 사용하지 마세요.
5. Java 26에서 실행 가능한 Gradle Wrapper를 사용하세요. Gradle 9.6.0 이상을 우선하되 선택한 Fabric Loom 버전이 실제로 지원하는 Gradle 버전인지 확인하세요.
6. toolchain 자동 다운로드에 의존하지 마세요. Java 설정은 build.gradle 한 곳에서만 정의하세요.

[Gradle 및 빌드 안정성]
1. gradle.properties에 `minecraft_version={version}`을 반드시 넣고 build.gradle은 이 속성을 읽으세요. Minecraft 버전을 여러 파일에 중복 하드코딩하지 마세요.
2. Loom, Loader, Fabric API, Gradle 버전은 gradle.properties에서 관리하세요. settings.gradle에는 필요한 pluginManagement 저장소(Fabric Maven 및 Gradle Plugin Portal)를 정확히 선언하세요.
3. Gradle Wrapper 파일 4종을 모두 포함하고 실제 배포되는 Gradle 버전을 가리키게 하세요.
4. gradlew.bat가 공백이 포함된 Windows 경로에서도 작동하도록 표준 Gradle Wrapper 파일을 포함하세요. 직접 축약하거나 임의 수정하지 마세요.
5. 프로젝트 루트에서 `gradlew.bat clean build --no-daemon` 명령으로 빌드할 수 있어야 합니다.
6. ZIP 내부에 빈 파일, 가짜 구현, TODO만 있는 메서드, 누락된 리소스, 존재하지 않는 클래스 참조를 만들지 마세요.
7. ZIP의 최상위 폴더가 한 겹 있더라도 그 안에서 Wrapper를 찾을 수 있게 구조를 일관되게 유지하세요.
8. 모든 텍스트 파일은 UTF-8로 저장하세요.
9. 가능하면 실제 clean build를 실행하고 오류를 수정하세요. 실행하지 못했다면 성공했다고 주장하지 말고 미검증 항목을 명시하세요.
10. 빌드 후 build/libs에서 sources, javadoc, dev용 JAR를 제외한 실제 배포용 JAR를 확인하세요.

[모드 설계 안정성]
1. 클라이언트 전용 코드와 공통/서버 코드를 분리하고 전용 서버에서 클라이언트 클래스 참조로 크래시가 나지 않게 하세요.
2. 실제 구현한 entrypoint만 fabric.mod.json에 등록하세요.
3. 월드·플레이어·대상 객체가 없거나 이미 사라진 상태를 검사하세요.
4. 월드와 엔티티 변경은 Minecraft 메인 스레드에서 실행하세요. 무거운 작업을 매 틱 반복하지 마세요.
5. Fabric API 이벤트로 해결할 수 있으면 Mixin보다 이벤트를 우선하세요. 불필요한 @Overwrite는 금지합니다.
6. 설정 파일은 Fabric config 경로를 사용하고 손상/누락 시 기본값으로 복구하세요. 절대 경로를 하드코딩하지 마세요.
7. 서버 동기화가 필요한 기능은 서버 권한과 패킷 검증을 고려하세요. 필요 없는 네트워크 코드는 추가하지 마세요.
8. 반복적인 틱 로그나 민감한 경로를 무분별하게 출력하지 마세요.

[fabric.mod.json 검증]
1. mod id는 소문자 영문, 숫자, 밑줄만 사용하고 Java package 및 리소스 경로와 일치시키세요.
2. 실제 구현된 entrypoint와 mixin config만 등록하세요.
3. minecraft, fabricloader, fabric-api 의존성 범위를 실제 대상 버전에 맞게 설정하세요.
4. 클라이언트 전용인지 양쪽 환경 지원인지 정확히 선언하세요.

[최종 제출 전 체크리스트]
- 선택한 Minecraft/Fabric/Loom/Gradle 버전의 실제 게시 여부와 호환성을 확인했는가?
- 26.1+이면 `net.fabricmc.fabric-loom`을 사용하고 Fabric Loader/API는 공식 예제처럼 `implementation`으로 선언했는가?
- `modImplementation`을 사용했다면 Loom 플러그인이 실제로 적용되어 해당 구성이 생성되는지 확인했는가?
- Java toolchain=26이며 26.3의 options.release=25인가?
- Gradle Wrapper와 Windows 실행 파일이 모두 포함됐는가?
- ZIP을 새 폴더에 풀고 `gradlew.bat clean build --no-daemon`이 실행되는가?
- fabric.mod.json, entrypoint, mixin 설정과 실제 파일이 일치하는가?
- 전용 서버에서 클라이언트 전용 클래스 참조가 없는가?
- 배포용 JAR가 build/libs에 생성되는가?

[공식 참고 자료]
- Fabric 개발 버전표: https://fabricmc.net/develop/
- Fabric Loom 문서: https://docs.fabricmc.net/develop/loom/
- Fabric 포팅 가이드: https://docs.fabricmc.net/develop/porting/
- Fabric 예제 모드(선택한 버전의 브랜치 확인): https://github.com/FabricMC/fabric-example-mod
- Gradle Java 호환성: https://docs.gradle.org/current/userguide/compatibility.html
- Gradle Java toolchain: https://docs.gradle.org/current/userguide/toolchains.html

[모드 기능]
여기에 원하는 모드 기능을 구체적으로 작성하세요.

완성된 프로젝트 전체를 하나의 ZIP으로 제공하세요. Java 파일 몇 개만 제공하지 마세요. 사용한 Minecraft/Fabric/Loom/Gradle/Java 버전, 공식 자료 확인 여부, 실제 빌드 테스트 여부와 생성된 배포용 JAR 파일명을 최종 답변에 적으세요."##;

const PROMPT_EN: &str = r##"Create a Minecraft Java Edition Fabric mod.

[Target]
- Minecraft version: {version}
- Mod loader: Fabric
- Deliverable: a complete project ZIP that can be built on Windows with the Gradle Wrapper
- Write the explanation and usage instructions in English
- ModForge will extract the ZIP, run gradlew.bat clean build --no-daemon, and look for the distributable JAR.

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
1. Use only Fabric Loader, Fabric Loom, Gradle, and (if needed) Fabric API versions that are actually published for the selected Minecraft version.
2. Verify that each version exists and is compatible using the official Fabric development version table and the Fabric Maven repository. Do not invent versions you could not verify; report them as unverified.
3. Do not add Fabric API if it is not needed. If it is needed, use the build that is exactly compatible with the selected Minecraft version.
4. Minecraft 26.1 and newer are non-obfuscated versions. You must use the `net.fabricmc.fabric-loom` plugin ID and must not mix in the older remap plugin or mappings configuration.
5. For Minecraft 26.1 and newer, declare Fabric Loader and Fabric API dependencies with `implementation`, as in the official 26.3 example.
6. `modImplementation` is a mod dependency configuration provided by Fabric Loom. If you use it for other mod dependencies, verify that the Loom plugin is actually applied and that the configuration is created. If you get `Could not find method modImplementation()`, do not blindly rename the dependency configuration; first check the Loom plugin ID, version, and whether it is applied in the plugins block.
7. For Minecraft 1.21.11 and older, use the official remap setup for that version, such as `net.fabricmc.fabric-loom-remap`. Do not mix it with the 26.1+ setup.
8. Use only classes, methods, events, registries, data formats, and method signatures that actually exist in the selected Minecraft version. Do not copy examples from other versions as they are.
9. If you use Mixin, verify the target class, method, descriptor, and injection point against the actual source or bytecode of that version. Do not hide failures with guessed method names or `require=0`.
10. Validate the Gradle configuration and API usage against the branch of the official Fabric example project that matches the selected version.

[Java 26 build environment — important]
1. Only JDK 26 is installed on the build PC. The Gradle JVM and the Java toolchain must use JDK 26.
2. Set the Java toolchain in build.gradle to `JavaLanguageVersion.of(26)`. Do not request a Java 25 toolchain.
3. For Minecraft 26.3, compile with JDK 26 but set `options.release = 25` so the output is Java 25-compatible class files. toolchain=26 and release=25 serve different purposes.
4. For other Minecraft versions, check the official minimum Java runtime version and apply it to `options.release`. Keep the toolchain at JDK 26, and do not use APIs that are not supported by that Java version.
5. Use a Gradle Wrapper that can run on Java 26. Prefer Gradle 9.6.0 or newer, but verify that the selected Fabric Loom version actually supports that Gradle version.
6. Do not rely on automatic toolchain downloads. Define the Java settings in one place only: build.gradle.

[Gradle and build reliability]
1. Put `minecraft_version={version}` in gradle.properties and have build.gradle read it. Do not hardcode the Minecraft version in multiple files.
2. Manage the Loom, Loader, Fabric API, and Gradle versions in gradle.properties. In settings.gradle, correctly declare the required pluginManagement repositories (Fabric Maven and the Gradle Plugin Portal).
3. Include all four Gradle Wrapper files and point them to a Gradle version that is actually distributed.
4. Include the standard Gradle Wrapper files so gradlew.bat works from Windows paths that contain spaces. Do not shorten or modify them by hand.
5. The project must build from the project root with `gradlew.bat clean build --no-daemon`.
6. Do not put empty files, fake implementations, TODO-only methods, missing resources, or references to non-existent classes in the ZIP.
7. Keep the structure consistent so the Wrapper can be found even if the ZIP has one extra top-level folder.
8. Save all text files as UTF-8.
9. If possible, run an actual clean build and fix the errors. If you could not run it, do not claim success, and list the unverified items clearly.
10. After the build, check build/libs for the actual distributable JAR, excluding the sources, javadoc, and dev JARs.

[Mod design reliability]
1. Separate client-only code from common/server code, and make sure client class references do not crash a dedicated server.
2. Register only the entrypoints you actually implemented in fabric.mod.json.
3. Check for a missing or already removed world, player, or target object.
4. Run world and entity changes on the Minecraft main thread. Do not repeat heavy work every tick.
5. If a Fabric API event can solve the problem, prefer it over Mixin. Unnecessary @Overwrite is prohibited.
6. Use the Fabric config directory for configuration files and restore defaults when a file is missing or corrupted. Do not hardcode absolute paths.
7. For features that need server synchronization, consider server authority and packet validation. Do not add network code that is not needed.
8. Do not print repetitive per-tick logs or sensitive paths indiscriminately.

[fabric.mod.json validation]
1. Use only lowercase letters, digits, and underscores in the mod id, and keep it consistent with the Java package and resource paths.
2. Register only the entrypoints and mixin configs that are actually implemented.
3. Set the minecraft, fabricloader, and fabric-api dependency ranges to match the actual target version.
4. Declare accurately whether the mod is client-only or supports both environments.

[Final checklist before submitting]
- Did you verify that the selected Minecraft/Fabric/Loom/Gradle versions are actually published and compatible?
- For 26.1+, did you use `net.fabricmc.fabric-loom` and declare Fabric Loader/API with `implementation`, as in the official example?
- If you used `modImplementation`, did you verify that the Loom plugin is actually applied and that the configuration is created?
- Is the Java toolchain 26, and is options.release 25 for 26.3?
- Are the Gradle Wrapper and the Windows launcher files all included?
- When the ZIP is extracted into a new folder, does `gradlew.bat clean build --no-daemon` run?
- Do fabric.mod.json, entrypoints, and mixin configs match the actual files?
- Is there no client-only class reference on a dedicated server?
- Is the distributable JAR created in build/libs?

[Official references]
- Fabric development version table: https://fabricmc.net/develop/
- Fabric Loom documentation: https://docs.fabricmc.net/develop/loom/
- Fabric porting guide: https://docs.fabricmc.net/develop/porting/
- Fabric example mod (check the branch for the selected version): https://github.com/FabricMC/fabric-example-mod
- Gradle Java compatibility: https://docs.gradle.org/current/userguide/compatibility.html
- Gradle Java toolchains: https://docs.gradle.org/current/userguide/toolchains.html

[Mod features]
Describe the desired mod features here.

Provide the complete project as a single ZIP. Do not provide just a few Java files. In your final answer, state the Minecraft/Fabric/Loom/Gradle/Java versions used, whether you verified them against official sources, whether you ran an actual build test, and the file name of the generated distributable JAR."##;
