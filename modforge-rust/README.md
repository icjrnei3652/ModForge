# ModForge

[English](README.md) | [한국어](README_KO.md)

A Rust + egui desktop application for preparing and building Minecraft Fabric mod projects from ZIP files.

## Features

- Retrieves Minecraft version information from the Mojang version manifest.
- Supports Korean and English interface languages.
- Displays and copies AI prompts for Fabric mod generation.
- Imports Fabric mod projects from ZIP files.
- Extracts projects and updates Minecraft version settings when supported.
- Runs Gradle Wrapper builds and displays logs.
- Copies the resulting mod JAR into `ModForge-output`.

## Requirements

- Rust and Cargo
- A compatible Java Development Kit (JDK)
- Internet connection for version information and Gradle dependencies

## Build

```
cargo build --release
```

The executable is generated in:

```
target/release/
```

To run during development:

```
cargo run
```

## Project Structure

- `src/` — Application source code
- `Cargo.toml` — Rust dependencies and configuration
- `Cargo.lock` — Locked dependency versions
- `README_KO.md` — Korean documentation
- `ModForge-AI-Prompt-KO-v3.txt` — Korean AI prompt

## Notes

- Build success depends on the imported project's Gradle configuration, Fabric versions, and installed JDK.
- Do not upload passwords, API keys, or access tokens.

## License

No license has been specified yet.
