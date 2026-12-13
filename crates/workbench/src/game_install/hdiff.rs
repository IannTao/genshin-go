//! Applies an HDIFF13 patch produced by hdiffpatch.
//!
//! Only the `HDIFF13` serialized format is handled, with no compression or
//! Zstandard compression, which is what the official Sophon patch bundles use.
//! The layout follows hdiffpatch's `patch.c`: a textual header, packed sizes,
//! then four sections (covers, RLE control, RLE codes, and new data).

use super::format_bytes;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
};

const MAX_HEADER: usize = 64;

struct Cover {
    old_pos: u64,
    new_pos: u64,
    length: u64,
}

/// Applies `length` bytes of HDIFF13 data at `offset` in `bundle` to `out`.
///
/// `old` is the pre-update file for modified files, or `None` for new files.
pub(super) fn apply(
    old: Option<&mut File>,
    bundle: &mut File,
    offset: u64,
    length: u64,
    out: &mut dyn Write,
) -> Result<(), String> {
    bundle.seek(SeekFrom::Start(offset)).map_err(io)?;
    let mut input = bundle.take(length);

    let magic = read_until(&mut input, b'&')?;
    if magic != b"HDIFF13" {
        return Err("增量补丁不是支持的 HDIFF13 格式".into());
    }
    let compression = read_until(&mut input, 0)?;
    let compression =
        std::str::from_utf8(&compression).map_err(|_| "增量补丁的压缩类型无效".to_owned())?;
    if !matches!(compression, "" | "zstd") {
        return Err(format!("增量补丁使用了未支持的压缩类型：{compression}"));
    }

    let new_size = read_packed(&mut input)?;
    let old_size = read_packed(&mut input)?;
    let old_length = match old.as_ref() {
        Some(file) => file.metadata().map_err(io)?.len(),
        None => 0,
    };
    if old_length != old_size {
        return Err(format!(
            "增量补丁期望的原文件大小 {}，实际 {}",
            format_bytes(old_size),
            format_bytes(old_length)
        ));
    }

    let cover_count = read_packed(&mut input)?;
    let cover_size = read_packed(&mut input)?;
    let compressed_cover = read_packed(&mut input)?;
    let ctrl_size = read_packed(&mut input)?;
    let compressed_ctrl = read_packed(&mut input)?;
    let code_size = read_packed(&mut input)?;
    let compressed_code = read_packed(&mut input)?;
    let new_data_size = read_packed(&mut input)?;
    let compressed_new_data = read_packed(&mut input)?;

    let cover = read_section(&mut input, cover_size, compressed_cover, compression)?;
    let ctrl = read_section(&mut input, ctrl_size, compressed_ctrl, compression)?;
    let code = read_section(&mut input, code_size, compressed_code, compression)?;
    let mut new_data = stream_section(&mut input, new_data_size, compressed_new_data, compression)?;

    let covers = parse_covers(&cover, cover_count, old_size, new_size)?;
    let mut old = old;
    let mut ctrl = ctrl.as_slice();
    let mut code = code.as_slice();
    let mut rle = Rle::default();
    let mut written = 0_u64;
    let mut new_back = 0_u64;
    for cover in &covers {
        if cover.new_pos < new_back {
            return Err("增量补丁的覆盖区间重叠".into());
        }
        let literal = cover.new_pos - new_back;
        if literal > 0 {
            copy_and_rle(&mut new_data, literal, &mut rle, &mut ctrl, &mut code, out)?;
            written += literal;
        }
        let file = old
            .as_mut()
            .ok_or_else(|| "增量补丁要求已有原文件".to_owned())?;
        file.seek(SeekFrom::Start(cover.old_pos)).map_err(io)?;
        let mut source = file.take(cover.length);
        copy_and_rle(
            &mut source,
            cover.length,
            &mut rle,
            &mut ctrl,
            &mut code,
            out,
        )?;
        written += cover.length;
        new_back = cover.new_pos + cover.length;
    }
    if new_back < new_size {
        let literal = new_size - new_back;
        copy_and_rle(&mut new_data, literal, &mut rle, &mut ctrl, &mut code, out)?;
        written += literal;
    }
    if written != new_size {
        return Err(format!(
            "增量补丁输出 {}，与声明的 {} 不符",
            format_bytes(written),
            format_bytes(new_size)
        ));
    }
    if !ctrl.is_empty() || !code.is_empty() {
        return Err("增量补丁的 RLE 数据没有用尽".into());
    }
    let mut extra = [0_u8; 1];
    if new_data.read(&mut extra).map_err(io)? != 0 {
        return Err("增量补丁的新数据没有用尽".into());
    }
    Ok(())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "Converts owned io::Error values in Result::map_err."
)]
fn io(error: std::io::Error) -> String {
    error.to_string()
}

fn read_until(input: &mut impl Read, end: u8) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    loop {
        if bytes.len() >= MAX_HEADER {
            return Err("增量补丁头部过长".into());
        }
        let mut byte = [0_u8; 1];
        input.read_exact(&mut byte).map_err(io)?;
        if byte[0] == end {
            return Ok(bytes);
        }
        bytes.push(byte[0]);
    }
}

fn read_byte(input: &mut impl Read) -> Result<u8, String> {
    let mut byte = [0_u8; 1];
    input.read_exact(&mut byte).map_err(io)?;
    Ok(byte[0])
}

fn read_packed(input: &mut impl Read) -> Result<u64, String> {
    read_tagged(input, 0, None)
}

/// Reads the variable-length integer shared by the header and the cover code.
///
/// `tag_bits` high bits of the first byte are reserved for a tag; `first`
/// supplies an already consumed first byte.
fn read_tagged(input: &mut impl Read, tag_bits: u8, first: Option<u8>) -> Result<u64, String> {
    let code = match first {
        Some(code) => code,
        None => read_byte(input)?,
    };
    let mut value = u64::from(code & ((1 << (7 - tag_bits)) - 1));
    if code & (1 << (7 - tag_bits)) != 0 {
        loop {
            let code = read_byte(input)?;
            if value >> 57 != 0 {
                return Err("增量补丁的整数溢出".into());
            }
            value = (value << 7) | u64::from(code & 0x7F);
            if code & 0x80 == 0 {
                break;
            }
        }
    }
    Ok(value)
}

fn decompress<'a>(
    input: &'a mut (dyn Read + 'a),
    raw: u64,
    compressed: u64,
    compression: &str,
) -> Result<Box<dyn Read + 'a>, String> {
    let limited = input.take(if compressed > 0 { compressed } else { raw });
    if compressed > 0 {
        if compression != "zstd" {
            return Err("增量补丁缺少对应的解压支持".into());
        }
        let decoder =
            zstd::stream::read::Decoder::new(limited).map_err(|error| error.to_string())?;
        Ok(Box::new(decoder.take(raw)))
    } else {
        Ok(Box::new(limited))
    }
}

fn read_section(
    input: &mut impl Read,
    raw: u64,
    compressed: u64,
    compression: &str,
) -> Result<Vec<u8>, String> {
    let reader = decompress(input, raw, compressed, compression)?;
    let limit = raw
        .checked_add(1)
        .ok_or_else(|| "增量补丁的段大小溢出".to_owned())?;
    let mut bytes = Vec::new();
    reader.take(limit).read_to_end(&mut bytes).map_err(io)?;
    if bytes.len() as u64 != raw {
        return Err("增量补丁的段长度与声明不符".into());
    }
    Ok(bytes)
}

fn stream_section<'a>(
    input: &'a mut impl Read,
    raw: u64,
    compressed: u64,
    compression: &str,
) -> Result<Box<dyn Read + 'a>, String> {
    decompress(input, raw, compressed, compression)
}

fn parse_covers(
    cover: &[u8],
    count: u64,
    old_size: u64,
    new_size: u64,
) -> Result<Vec<Cover>, String> {
    let mut input = cover;
    let mut covers = Vec::new();
    let mut old_back = 0_u64;
    let mut new_back = 0_u64;
    for _ in 0..count {
        let sign = read_byte(&mut input)?;
        let negative = sign >> 7 != 0;
        let delta = read_tagged(&mut input, 1, Some(sign))?;
        old_back = if negative {
            old_back
                .checked_sub(delta)
                .ok_or_else(|| "增量补丁的旧文件偏移下溢".to_owned())?
        } else {
            old_back
                .checked_add(delta)
                .ok_or_else(|| "增量补丁的旧文件偏移溢出".to_owned())?
        };
        let copy_length = read_packed(&mut input)?;
        let length = read_packed(&mut input)?;
        new_back = new_back
            .checked_add(copy_length)
            .ok_or_else(|| "增量补丁的新文件偏移溢出".to_owned())?;
        if old_back
            .checked_add(length)
            .is_none_or(|end| end > old_size)
            || new_back
                .checked_add(length)
                .is_none_or(|end| end > new_size)
        {
            return Err("增量补丁的覆盖区间超出文件范围".into());
        }
        covers.push(Cover {
            old_pos: old_back,
            new_pos: new_back,
            length,
        });
        old_back = old_back
            .checked_add(length)
            .ok_or_else(|| "增量补丁的旧文件偏移溢出".to_owned())?;
        new_back = new_back
            .checked_add(length)
            .ok_or_else(|| "增量补丁的新文件偏移溢出".to_owned())?;
    }
    Ok(covers)
}

/// Persistent byte-RLE state shared by every cover of one patch.
#[derive(Default)]
struct Rle {
    set_length: u64,
    set_value: u8,
    copy_length: u64,
}

fn copy_and_rle(
    source: &mut impl Read,
    length: u64,
    rle: &mut Rle,
    ctrl: &mut &[u8],
    code: &mut &[u8],
    out: &mut dyn Write,
) -> Result<(), String> {
    let mut remaining = length;
    apply_pending(source, &mut remaining, rle, code, out)?;
    while remaining > 0 {
        let sign = read_byte(ctrl)?;
        let kind = sign >> 6;
        let run = read_tagged(ctrl, 2, Some(sign))?
            .checked_add(1)
            .ok_or_else(|| "增量补丁的 RLE 长度溢出".to_owned())?;
        match kind {
            3 => rle.copy_length = run,
            2 => {
                rle.set_length = run;
                rle.set_value = read_byte(code)?;
            }
            _ => {
                rle.set_length = run;
                rle.set_value = 0_u8.wrapping_sub(kind);
            }
        }
        apply_pending(source, &mut remaining, rle, code, out)?;
    }
    Ok(())
}

fn apply_pending(
    source: &mut impl Read,
    remaining: &mut u64,
    rle: &mut Rle,
    code: &mut &[u8],
    out: &mut dyn Write,
) -> Result<(), String> {
    if rle.set_length > 0 {
        let step = rle.set_length.min(*remaining);
        for _ in 0..step {
            let byte = read_byte(source)?.wrapping_add(rle.set_value);
            out.write_all(&[byte]).map_err(io)?;
        }
        rle.set_length -= step;
        *remaining -= step;
    }
    while rle.copy_length > 0 && *remaining > 0 {
        let step = rle.copy_length.min(*remaining);
        for _ in 0..step {
            let byte = read_byte(source)?;
            let add = read_byte(code)?;
            out.write_all(&[byte.wrapping_add(add)]).map_err(io)?;
        }
        rle.copy_length -= step;
        *remaining -= step;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn packed(value: u64, out: &mut Vec<u8>) {
        let mut value = value;
        while value >= 0x80 {
            out.push(u8::try_from(value & 0x7F).unwrap_or_default() | 0x80);
            value >>= 7;
        }
        out.push(u8::try_from(value).unwrap_or_default());
    }

    fn tagged(value: u64, tag_bits: u8, out: &mut Vec<u8>) {
        let first_bits = 7 - tag_bits;
        let low = u8::try_from(value & ((1 << first_bits) - 1)).unwrap_or_default();
        let rest = value >> first_bits;
        if rest == 0 {
            out.push(low);
        } else {
            out.push(low | (1 << first_bits));
            packed(rest, out);
        }
    }

    #[derive(Default)]
    struct Fixture {
        new_size: u64,
        old_size: u64,
        cover: Vec<u8>,
        ctrl: Vec<u8>,
        code: Vec<u8>,
        new_data: Vec<u8>,
        compression: &'static str,
        compress_new_data: bool,
    }

    impl Fixture {
        fn encode(&self, cover_count: u64) -> Vec<u8> {
            let mut out = b"HDIFF13&".to_vec();
            out.extend_from_slice(self.compression.as_bytes());
            out.push(0);
            packed(self.new_size, &mut out);
            packed(self.old_size, &mut out);
            packed(cover_count, &mut out);
            let (new_data, compressed_size) = if self.compress_new_data {
                let compressed =
                    zstd::stream::encode_all(self.new_data.as_slice(), 1).unwrap_or_default();
                let size = compressed.len();
                (compressed, size)
            } else {
                (self.new_data.clone(), 0)
            };
            for (raw, compressed) in [
                (self.cover.len(), 0),
                (self.ctrl.len(), 0),
                (self.code.len(), 0),
                (new_data.len(), compressed_size),
            ] {
                packed(raw as u64, &mut out);
                packed(compressed as u64, &mut out);
            }
            out.extend_from_slice(&self.cover);
            out.extend_from_slice(&self.ctrl);
            out.extend_from_slice(&self.code);
            out.extend_from_slice(&new_data);
            out
        }
    }

    fn temp_file(name: &str, bytes: &[u8]) -> Result<(PathBuf, File), String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "genshin-go-hdiff-{}-{unique}-{name}",
            std::process::id()
        ));
        std::fs::write(&path, bytes).map_err(io)?;
        let file = File::open(&path).map_err(io)?;
        Ok((path, file))
    }

    fn run(fixture: &Fixture, cover_count: u64, old: Option<&[u8]>) -> Result<Vec<u8>, String> {
        let diff = fixture.encode(cover_count);
        let (_diff_path, mut diff_file) = temp_file("diff", &diff)?;
        let mut old_file = old.map(|bytes| temp_file("old", bytes)).transpose()?;
        let old_handle = old_file.as_mut().map(|(_, file)| file);
        let mut output = Vec::new();
        let result = apply(
            old_handle,
            &mut diff_file,
            0,
            diff.len() as u64,
            &mut output,
        );
        result.map(|()| output)
    }

    fn copy_ctrl(run: u64) -> Vec<u8> {
        // Type 0 adds zero to each byte: a plain copy with no code stream.
        let mut ctrl = Vec::new();
        tagged(run - 1, 2, &mut ctrl);
        ctrl
    }

    #[test]
    fn reconstructs_a_new_file_from_literal_data() -> Result<(), String> {
        let fixture = Fixture {
            new_size: 5,
            ctrl: copy_ctrl(5),
            new_data: b"hello".to_vec(),
            ..Fixture::default()
        };
        assert_eq!(run(&fixture, 0, None)?, b"hello");
        Ok(())
    }

    #[test]
    fn reconstructs_a_cover_copy_interleaved_with_literals() -> Result<(), String> {
        // New file: "ab" + old[2..5] -> "ab234" for old "01234".
        let mut cover = Vec::new();
        tagged(2, 1, &mut cover); // positive old offset delta
        packed(2, &mut cover); // literal bytes before the cover
        packed(3, &mut cover); // cover length
        let fixture = Fixture {
            new_size: 5,
            old_size: 5,
            cover,
            ctrl: copy_ctrl(5),
            new_data: b"ab".to_vec(),
            ..Fixture::default()
        };
        assert_eq!(run(&fixture, 1, Some(b"01234"))?, b"ab234");
        Ok(())
    }

    #[test]
    fn applies_byte_rle_transformations() -> Result<(), String> {
        // ctrl type 2 (add a value), run 2, value 1: "ab" -> "bc".
        let mut ctrl = Vec::new();
        tagged(1, 2, &mut ctrl);
        ctrl[0] |= 2 << 6;
        let fixture = Fixture {
            new_size: 2,
            ctrl,
            code: vec![1],
            new_data: b"ab".to_vec(),
            ..Fixture::default()
        };
        assert_eq!(run(&fixture, 0, None)?, b"bc");

        // ctrl type 0 (add zero), run 3 leaves the bytes unchanged.
        let mut ctrl = Vec::new();
        tagged(2, 2, &mut ctrl);
        let fixture = Fixture {
            new_size: 3,
            ctrl,
            new_data: b"abc".to_vec(),
            ..Fixture::default()
        };
        assert_eq!(run(&fixture, 0, None)?, b"abc");
        Ok(())
    }

    #[test]
    fn decompresses_zstd_sections() -> Result<(), String> {
        let fixture = Fixture {
            new_size: 6,
            ctrl: copy_ctrl(6),
            new_data: b"zstd!!".to_vec(),
            compression: "zstd",
            compress_new_data: true,
            ..Fixture::default()
        };
        assert_eq!(run(&fixture, 0, None)?, b"zstd!!");
        Ok(())
    }

    #[test]
    fn rejects_wrong_old_size_and_unknown_compression() {
        let mut fixture = Fixture {
            new_size: 1,
            old_size: 3,
            new_data: b"a".to_vec(),
            ..Fixture::default()
        };
        assert!(run(&fixture, 0, None).is_err());
        fixture.old_size = 0;
        fixture.compression = "lzma";
        assert!(run(&fixture, 0, None).is_err());
    }

    #[test]
    fn rejects_a_truncated_patch() -> Result<(), String> {
        let fixture = Fixture {
            new_size: 5,
            new_data: b"hello".to_vec(),
            ..Fixture::default()
        };
        let diff = fixture.encode(0);
        let (_path, mut file) = temp_file("truncated", &diff[..diff.len() - 2])?;
        let mut output = Vec::new();
        let result = apply(None, &mut file, 0, (diff.len() - 2) as u64, &mut output);
        assert!(result.is_err());
        Ok(())
    }
}
