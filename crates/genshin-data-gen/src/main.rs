//! Command line entry point for the offline data repository generator.
//!
//! Argument parsing is intentionally hand written: the desktop launcher must
//! never inherit an argument-parsing framework through this crate.

use std::io::Write;
use std::path::PathBuf;

use genshin_data_gen::{BuildOptions, GenError, build, verify};

const HELP: &str = "\
genshin-data-gen — 离线生成与校验原神游戏数据仓库

用法：
  genshin-data-gen build --anime-game-data <目录> --snap-metadata <目录> \
      --genshin-db <目录> --output <目录> [--game-version <版本>] \
      [--generated-at <RFC3339>] [--overwrite]
  genshin-data-gen verify --repository <目录>
  genshin-data-gen --help

build  读取三个本地检出目录，融合字段并写出分目录数据仓库。
verify 离线校验数据仓库的清单哈希、Schema、键唯一性、引用与计数。
";

#[derive(Debug)]
enum Command {
    Build(BuildOptions),
    Verify(PathBuf),
    Help,
}

fn main() {
    let code = match run(std::env::args().skip(1).collect()) {
        Ok(()) => 0,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "错误：{error}");
            1
        }
    };
    std::process::exit(code);
}

fn run(arguments: Vec<String>) -> Result<(), GenError> {
    match parse(arguments)? {
        Command::Help => {
            let mut stdout = std::io::stdout();
            stdout
                .write_all(HELP.as_bytes())
                .map_err(|source| GenError::Io {
                    path: PathBuf::from("<stdout>"),
                    source,
                })?;
            Ok(())
        }
        Command::Build(options) => {
            let report = build(&options)?;
            let mut stdout = std::io::stdout();
            let _ = writeln!(
                stdout,
                "已生成数据仓库：{}（游戏版本 {}，{} 个文件，{} 条冲突，{} 条告警）",
                report.output.display(),
                report.game_version,
                report.files,
                report.conflicts,
                report.warnings
            );
            for (domain, count) in &report.counts {
                let _ = writeln!(stdout, "  {domain}: {count}");
            }
            Ok(())
        }
        Command::Verify(repository) => {
            let report = verify(&repository)?;
            let mut stdout = std::io::stdout();
            let _ = writeln!(
                stdout,
                "校验通过：{}（游戏版本 {}，{} 个文件）",
                report.repository.display(),
                report.game_version,
                report.files
            );
            Ok(())
        }
    }
}

fn parse(arguments: Vec<String>) -> Result<Command, GenError> {
    let Some(command) = arguments.first().cloned() else {
        return Ok(Command::Help);
    };
    if matches!(command.as_str(), "--help" | "-h" | "help") {
        return Ok(Command::Help);
    }
    let mut parser = Parser {
        arguments,
        index: 1,
    };
    match command.as_str() {
        "build" => {
            let anime_game_data = parser.required_path("--anime-game-data")?;
            let snap_metadata = parser.required_path("--snap-metadata")?;
            let genshin_db = parser.required_path("--genshin-db")?;
            let output = parser.required_path("--output")?;
            let game_version = parser
                .optional_value("--game-version")?
                .unwrap_or_else(|| "unknown".to_owned());
            let generated_at = parser.optional_value("--generated-at")?;
            let overwrite = parser.flag("--overwrite");
            parser.finish()?;
            Ok(Command::Build(BuildOptions {
                anime_game_data,
                snap_metadata,
                genshin_db,
                output,
                game_version,
                generated_at,
                overwrite,
            }))
        }
        "verify" => {
            let repository = parser.required_path("--repository")?;
            parser.finish()?;
            Ok(Command::Verify(repository))
        }
        other => Err(GenError::Usage(format!("未知子命令 `{other}`"))),
    }
}

struct Parser {
    arguments: Vec<String>,
    index: usize,
}

impl Parser {
    fn required_path(&mut self, flag: &str) -> Result<PathBuf, GenError> {
        self.optional_value(flag)?
            .map(PathBuf::from)
            .ok_or_else(|| GenError::Usage(format!("缺少必填参数 {flag}")))
    }

    fn optional_value(&mut self, flag: &str) -> Result<Option<String>, GenError> {
        let Some(position) = self.arguments[self.index..]
            .iter()
            .position(|argument| argument == flag)
        else {
            return Ok(None);
        };
        let position = self.index + position;
        let value = self
            .arguments
            .get(position + 1)
            .ok_or_else(|| GenError::Usage(format!("{flag} 缺少取值")))?
            .clone();
        if value.starts_with("--") {
            return Err(GenError::Usage(format!("{flag} 缺少取值")));
        }
        self.arguments.drain(position..=position + 1);
        Ok(Some(value))
    }

    fn flag(&mut self, flag: &str) -> bool {
        let Some(position) = self.arguments[self.index..]
            .iter()
            .position(|argument| argument == flag)
        else {
            return false;
        };
        self.arguments.remove(self.index + position);
        true
    }

    fn finish(&self) -> Result<(), GenError> {
        if self.index < self.arguments.len() {
            return Err(GenError::Usage(format!(
                "无法识别的参数 `{}`",
                self.arguments[self.index]
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
#[expect(
    clippy::expect_used,
    reason = "command-line parser fixtures fail fast with their context"
)]
mod tests {
    use super::*;

    #[test]
    fn parses_build_with_all_flags() {
        let command = parse(
            [
                "build",
                "--anime-game-data",
                "a",
                "--snap-metadata",
                "s",
                "--genshin-db",
                "g",
                "--output",
                "o",
                "--game-version",
                "7.2",
                "--generated-at",
                "2026-01-01T00:00:00Z",
                "--overwrite",
            ]
            .into_iter()
            .map(ToOwned::to_owned)
            .collect(),
        )
        .expect("parses");
        let Command::Build(options) = command else {
            panic!("expected build command");
        };
        assert_eq!(options.game_version, "7.2");
        assert!(options.overwrite);
        assert_eq!(
            options.generated_at.as_deref(),
            Some("2026-01-01T00:00:00Z")
        );
    }

    #[test]
    fn rejects_unknown_flags() {
        let error = parse(
            ["verify", "--repository", "r", "--unknown"]
                .into_iter()
                .map(ToOwned::to_owned)
                .collect(),
        )
        .expect_err("unknown flag fails");
        assert!(error.to_string().contains("--unknown"));
    }
}
