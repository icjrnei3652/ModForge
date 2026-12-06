# ModForge

[English](README.md) | [한국어](README_KO.md)

ZIP 파일로 가져온 마인크래프트 Fabric 모드 프로젝트를 준비하고 빌드하는 Rust + egui 데스크톱 애플리케이션입니다.

## 기능

- Mojang 버전 매니페스트에서 마인크래프트 버전 정보를 가져옵니다.
- 한국어와 영어 인터페이스를 지원합니다.
- Fabric 모드 생성용 AI 프롬프트를 표시하고 복사할 수 있습니다.
- ZIP 파일에서 Fabric 모드 프로젝트를 가져옵니다.
- 프로젝트를 압축 해제하고, 지원되는 경우 마인크래프트 버전 설정을 갱신합니다.
- Gradle Wrapper 빌드를 실행하고 로그를 표시합니다.
- 빌드된 모드 JAR을 `ModForge-output` 폴더로 복사합니다.

## 요구 사항

- Rust 및 Cargo
- 호환되는 Java Development Kit (JDK)
- 버전 정보 조회와 Gradle 의존성 다운로드를 위한 인터넷 연결

## 빌드

```
cargo build --release
```

실행 파일은 다음 위치에 생성됩니다.

```
target/release/
```

개발 중에 실행하려면:

```
cargo run
```

## 프로젝트 구조

- `src/` — 애플리케이션 소스 코드
- `Cargo.toml` — Rust 의존성 및 설정
- `Cargo.lock` — 고정된 의존성 버전
- `README_KO.md` — 한국어 문서
- `ModForge-AI-Prompt-KO-v3.txt` — 한국어 AI 프롬프트

## 참고 사항

- 빌드 성공 여부는 가져온 프로젝트의 Gradle 설정, Fabric 버전, 설치된 JDK에 따라 달라집니다.
- 비밀번호, API 키, 액세스 토큰은 업로드하지 마세요.

## 라이선스

아직 라이선스가 지정되지 않았습니다.
