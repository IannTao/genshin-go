//! Manifest path validation shared by full and incremental installs.

/// Rejects paths that could escape the game directory or name reserved devices.
pub(super) fn validate(path: &str) -> Result<(), String> {
    for name in path.split(['/', '\\']) {
        if name.is_empty()
            || name.ends_with(['.', ' '])
            || name.eq_ignore_ascii_case(super::MARKER)
            || name
                .chars()
                .any(|c| c.is_control() || ":*?\"<>|".contains(c))
        {
            return Err(format!("官方清单包含不安全的 Windows 路径：{path}"));
        }
        let stem = name
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        if matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|suffix| {
                matches!(
                    suffix,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        {
            return Err(format!("官方清单包含 Windows 保留设备名：{path}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_relative_game_paths_and_rejects_unsafe_names() {
        for path in ["YuanShen.exe", "YuanShen_Data/Persistent/audio_lang_14"] {
            assert!(validate(path).is_ok(), "{path}");
        }
        for path in [
            "",
            "/absolute",
            "trailing/",
            "nested//empty",
            "../escape",
            "dir/../escape",
            "C:/drive",
            "bad:name",
            "bad?.name",
            "CON",
            "dir/NUL.txt",
            "trailing.",
            "trailing ",
            ".genshin-go-install-id",
        ] {
            assert!(validate(path).is_err(), "{path}");
        }
    }
}
