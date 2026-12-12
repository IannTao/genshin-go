//! Command line entry point for the offline data repository generator.
//!
//! Argument parsing is intentionally hand written: the desktop launcher must
//! never inherit an argument-parsing framework through this crate.

use std::io::Write;
use std::path::PathBuf;

use genshin_data_gen::{
    BuildOptions, FetchOptions, GenError, PackOptions, build, fetch, pack, verify, verify_pack,
};

const HELP: &str = "\
genshin-data-gen — 离线生成、打包与校验原神游戏数据仓库

用法：
  genshin-data-gen build --anime-game-data <目录> --snap-metadata <目录> \
      --genshin-db <目录> --output <目录> [--observation-snapshot <文件>] \
      [--game-version <版本>] [--generated-at <RFC3339>] [--overwrite]
  genshin-data-gen pack --repository <目录> [--output <目录，默认 dist>] [--overwrite]
  genshin-data-gen verify [--repository <目录>] [--dist <目录>] [--release-minimums]
  genshin-data-gen fetch --anime-game-data <目录> --snap-metadata <目录> \
      --genshin-db <目录> --observation-output <文件> [--retries <次数>] \
      [--skip-git] [--skip-observation]
  genshin-data-gen --help

build  读取三个本地检出目录与可选观测枢离线快照，写出分目录数据仓库。
pack   从已验证仓库向 dist/ 输出 encyclopedia-v3 与 game-data-v2 及其 deflate 基线。
verify 离线校验数据仓库与/或打包产物；只给 --dist 时直接校验发布资产。
fetch  数据维护者专用联网工具：同步上游 Git 仓库并缓存观测枢 channel_id=189 快照。
";

#[derive(Debug)]
enum Command {
    Build(BuildOptions),
    Verify(VerifyCommand),
    Pack(PackOptions),
    Fetch(FetchOptions),
    Help,
}

#[derive(Debug)]
struct VerifyCommand {
    repository: Option<PathBuf>,
    dist: Option<PathBuf>,
    release_minimums: bool,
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

#[expect(
    clippy::too_many_lines,
    reason = "one match keeps every subcommand's report printing visible side by side"
)]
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
            if let Some(observation) = &report.observation {
                let _ = writeln!(
                    stdout,
                    "  观测枢快照：抓取于 {}，SHA-256 {}",
                    observation.fetched_at, observation.sha256
                );
            }
            for (kind, count) in &report.icons {
                let _ = writeln!(stdout, "  图标补齐 {kind}: {count}");
            }
            for (domain, count) in &report.counts {
                let _ = writeln!(stdout, "  {domain}: {count}");
            }
            Ok(())
        }
        Command::Verify(command) => {
            let mut stdout = std::io::stdout();
            if let Some(repository) = &command.repository {
                let report = verify(repository)?;
                let _ = writeln!(
                    stdout,
                    "校验通过：{}（游戏版本 {}，{} 个文件）",
                    report.repository.display(),
                    report.game_version,
                    report.files
                );
            }
            if let Some(dist) = &command.dist {
                let packed = verify_pack(dist, command.release_minimums)?;
                let _ = writeln!(
                    stdout,
                    "打包产物校验通过：{}（{} 个文件，游戏版本 {}）",
                    packed.output.display(),
                    packed.files,
                    packed.game_version
                );
                for (kind, count) in &packed.counts {
                    let _ = writeln!(stdout, "  {kind}: {count}");
                }
            }
            Ok(())
        }
        Command::Pack(options) => {
            let report = pack(&options)?;
            let mut stdout = std::io::stdout();
            let _ = writeln!(
                stdout,
                "已打包：{}（游戏版本 {}）",
                report.output.display(),
                report.game_version
            );
            for (name, artifact) in &report.files {
                let _ = writeln!(
                    stdout,
                    "  {name}: {} 字节，SHA-256 {}",
                    artifact.bytes, artifact.sha256
                );
            }
            Ok(())
        }
        Command::Fetch(options) => {
            let report = fetch(&options)?;
            let mut stdout = std::io::stdout();
            for line in &report.repositories {
                let _ = writeln!(
                    stdout,
                    "{}：{}（{}）",
                    line.name,
                    line.action,
                    line.path.display()
                );
            }
            if let Some(path) = &report.observation {
                let _ = writeln!(
                    stdout,
                    "观测枢快照：{}（{} 条）",
                    path.display(),
                    report.observation_entries
                );
            }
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
            let observation_snapshot = parser
                .optional_value("--observation-snapshot")?
                .map(PathBuf::from);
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
                observation_snapshot,
                output,
                game_version,
                generated_at,
                overwrite,
            }))
        }
        "verify" => {
            let repository = parser.optional_value("--repository")?.map(PathBuf::from);
            let dist = parser.optional_value("--dist")?.map(PathBuf::from);
            if repository.is_none() && dist.is_none() {
                return Err(GenError::Usage(
                    "verify 至少需要 --repository 或 --dist".to_owned(),
                ));
            }
            let release_minimums = parser.flag("--release-minimums");
            parser.finish()?;
            Ok(Command::Verify(VerifyCommand {
                repository,
                dist,
                release_minimums,
            }))
        }
        "pack" => {
            let repository = parser.required_path("--repository")?;
            let output = parser
                .optional_value("--output")?
                .map_or_else(|| PathBuf::from("dist"), PathBuf::from);
            let overwrite = parser.flag("--overwrite");
            parser.finish()?;
            Ok(Command::Pack(PackOptions {
                repository,
                output,
                overwrite,
            }))
        }
        "fetch" => {
            let anime_game_data = parser.required_path("--anime-game-data")?;
            let snap_metadata = parser.required_path("--snap-metadata")?;
            let genshin_db = parser.required_path("--genshin-db")?;
            let observation_output = parser.required_path("--observation-output")?;
            let retries = parser.optional_value("--retries")?.map_or(Ok(3), |value| {
                value
                    .parse::<u32>()
                    .map_err(|_| GenError::Usage(format!("--retries 不是整数：{value}")))
            })?;
            let skip_git = parser.flag("--skip-git");
            let skip_observation = parser.flag("--skip-observation");
            parser.finish()?;
            Ok(Command::Fetch(FetchOptions {
                anime_game_data,
                snap_metadata,
                genshin_db,
                observation_output,
                retries,
                skip_git,
                skip_observation,
            }))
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
    fn parses_pack_and_verify_dist_flags() {
        let pack = parse(
            ["pack", "--repository", "r", "--output", "d", "--overwrite"]
                .into_iter()
                .map(ToOwned::to_owned)
                .collect(),
        )
        .expect("parses pack");
        let Command::Pack(options) = pack else {
            panic!("expected pack command");
        };
        assert_eq!(options.output, PathBuf::from("d"));
        assert!(options.overwrite);

        let verify = parse(
            [
                "verify",
                "--repository",
                "r",
                "--dist",
                "d",
                "--release-minimums",
            ]
            .into_iter()
            .map(ToOwned::to_owned)
            .collect(),
        )
        .expect("parses verify");
        let Command::Verify(command) = verify else {
            panic!("expected verify command");
        };
        assert_eq!(command.dist, Some(PathBuf::from("d")));
        assert!(command.release_minimums);
    }

    #[test]
    fn verify_accepts_dist_only_and_rejects_missing_targets() {
        let dist_only = parse(
            ["verify", "--dist", "d"]
                .into_iter()
                .map(ToOwned::to_owned)
                .collect(),
        )
        .expect("parses dist-only verify");
        let Command::Verify(command) = dist_only else {
            panic!("expected verify command");
        };
        assert_eq!(command.repository, None);
        assert_eq!(command.dist, Some(PathBuf::from("d")));
        assert!(!command.release_minimums);

        let error = parse(["verify"].into_iter().map(ToOwned::to_owned).collect())
            .expect_err("verify without a target fails");
        assert!(error.to_string().contains("--repository 或 --dist"));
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
