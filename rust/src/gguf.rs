use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ModelInfo {
    pub name: String,
    pub architecture: String,
    pub quantization: String,
    pub bytes: u64,
    pub parameters: u64,
    pub native_context: u64,
    pub layers: u32,
    pub kv_heads: u32,
    pub key_length: u32,
    pub value_length: u32,
    pub full_attention_interval: u32,
    pub mtp: String,
    pub mtp_evidence: String,
    pub has_template: bool,
    pub reasoning: bool,
    pub tokenizer: String,
    pub vision: String,
    pub has_ple: bool,
    pub ple_parameters: u64,
    pub version: u32,
    pub shards: u32,
    pub metadata: BTreeMap<String, Value>,
}
impl ModelInfo {
    pub fn gib(&self) -> f64 {
        self.bytes as f64 / 1073741824.0
    }
    pub fn validated_flash_next(&self) -> bool {
        self.architecture.eq_ignore_ascii_case("qwen4exp")
            && self.layers == 48
            && self.bytes == 111_334_654_784
    }
    pub fn hybrid(&self) -> bool {
        self.full_attention_interval > 0
            || self.metadata.keys().any(|k| {
                k.starts_with(&format!("{}.ssm.", self.architecture))
                    || k == &format!("{}.attention.recurrent_layers", self.architecture)
            })
    }
}
struct Reader {
    file: File,
    length: u64,
}
impl Reader {
    fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        let length = file.metadata()?.len();
        Ok(Self { file, length })
    }
    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut b = [0; N];
        self.file.read_exact(&mut b)?;
        Ok(b)
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take()?))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take()?))
    }
    fn skip(&mut self, n: u64) -> Result<()> {
        let position = self.file.stream_position()?;
        ensure!(
            n <= self.length.saturating_sub(position),
            "Truncated GGUF value"
        );
        self.file.seek(SeekFrom::Current(i64::try_from(n)?))?;
        Ok(())
    }
    fn string(&mut self, keep: bool) -> Result<String> {
        let n = self.u64()?;
        ensure!(
            n <= 256 * 1024 * 1024 && n <= self.length.saturating_sub(self.file.stream_position()?),
            "Invalid GGUF string length"
        );
        if !keep || n > 1024 * 1024 {
            self.skip(n)?;
            return Ok(String::new());
        }
        let mut bytes = vec![0; usize::try_from(n)?];
        self.file.read_exact(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
    fn value(&mut self, kind: u32, keep: bool, depth: u32) -> Result<Value> {
        ensure!(depth <= 4, "Nested GGUF array exceeds inspection limit");
        Ok(match kind {
            0 => Value::from(self.take::<1>()?[0]),
            1 => Value::from(self.take::<1>()?[0] as i8),
            2 => Value::from(u16::from_le_bytes(self.take()?)),
            3 => Value::from(i16::from_le_bytes(self.take()?)),
            4 => Value::from(self.u32()?),
            5 => Value::from(i32::from_le_bytes(self.take()?)),
            6 => Value::from(f32::from_le_bytes(self.take()?)),
            7 => Value::from(self.take::<1>()?[0] != 0),
            8 => Value::from(self.string(keep)?),
            10 => Value::from(self.u64()?),
            11 => Value::from(i64::from_le_bytes(self.take()?)),
            12 => Value::from(f64::from_le_bytes(self.take()?)),
            9 => {
                let inner = self.u32()?;
                let count = self.u64()?;
                ensure!(count <= 20_000_000, "GGUF array exceeds inspection limit");
                let size = match inner {
                    0 | 1 | 7 => 1,
                    2 | 3 => 2,
                    4..=6 => 4,
                    10..=12 => 8,
                    _ => 0,
                };
                if size > 0 {
                    self.skip(count.checked_mul(size).context("GGUF array overflow")?)?;
                } else {
                    for _ in 0..count {
                        self.value(inner, false, depth + 1)?;
                    }
                }
                Value::from(format!("Array ({count} entries)"))
            }
            _ => bail!("Unknown GGUF metadata type {kind}"),
        })
    }
    fn header(&mut self) -> Result<(u32, u64, BTreeMap<String, Value>)> {
        ensure!(self.u32()? == 0x46554747, "Not a GGUF model");
        let version = self.u32()?;
        ensure!([2, 3].contains(&version), "Only GGUF v2/v3 are supported");
        let tensors = self.u64()?;
        let kv = self.u64()?;
        ensure!(
            tensors <= 2_000_000 && kv <= 100_000,
            "Unreasonable GGUF header count"
        );
        let mut metadata = BTreeMap::new();
        let mut retained = 0usize;
        for _ in 0..kv {
            let key = self.string(true)?;
            let kind = self.u32()?;
            let value = self.value(kind, true, 0)?;
            retained = retained
                .checked_add(key.len() + value.to_string().len())
                .context("Metadata size overflow")?;
            ensure!(
                retained <= 32 * 1024 * 1024,
                "GGUF inspection metadata exceeds 32 MiB"
            );
            ensure!(
                metadata.insert(key, value).is_none(),
                "Duplicate GGUF metadata key"
            );
        }
        Ok((version, tensors, metadata))
    }
}
fn number(meta: &BTreeMap<String, Value>, key: &str, fallback: u64) -> u64 {
    meta.get(key)
        .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()))
        .unwrap_or(fallback)
}
fn text(meta: &BTreeMap<String, Value>, key: &str, fallback: &str) -> String {
    meta.get(key)
        .and_then(Value::as_str)
        .unwrap_or(fallback)
        .into()
}
fn tensors(
    reader: &mut Reader,
    count: u64,
    info: &mut ModelInfo,
    ple: &mut u64,
    mtp: &mut bool,
) -> Result<()> {
    for _ in 0..count {
        let name = reader.string(true)?;
        let dimensions = reader.u32()?;
        ensure!((1..=8).contains(&dimensions), "Invalid tensor dimensions");
        let mut size = 1_u64;
        for _ in 0..dimensions {
            size = size
                .checked_mul(reader.u64()?)
                .context("Tensor parameter count overflow")?;
        }
        info.parameters = info
            .parameters
            .checked_add(size)
            .context("Model parameter count overflow")?;
        if name == "per_layer_token_embd.weight" {
            *ple = ple
                .checked_add(size)
                .context("PLE parameter count overflow")?;
        }
        reader.u32()?;
        let offset = reader.u64()?;
        ensure!(offset <= reader.length, "Invalid tensor offset");
        *mtp |= name.contains(".nextn.")
            || name.starts_with("mtp.")
            || name.contains(".mtp.")
            || name.contains("nextn_predict");
    }
    Ok(())
}
pub fn inspect(path: &Path) -> Result<ModelInfo> {
    let mut reader = Reader::open(path)?;
    let (version, count, metadata) = reader.header()?;
    let architecture = text(&metadata, "general.architecture", "Unknown");
    let a = &architecture;
    let embedding = number(&metadata, &format!("{a}.embedding_length"), 0);
    let heads = number(&metadata, &format!("{a}.attention.head_count"), 1).max(1);
    let key_length = number(
        &metadata,
        &format!("{a}.attention.key_length"),
        embedding / heads,
    );
    let template = text(&metadata, "tokenizer.chat_template", "");
    let file_type = number(&metadata, "general.file_type", u64::MAX);
    let quantization = match file_type {
        0 => "F32",
        1 => "F16",
        2 => "Q4_0",
        3 => "Q4_1",
        7 => "Q8_0",
        8 => "Q5_0",
        9 => "Q5_1",
        10 => "Q2_K",
        11 => "Q3_K_S",
        12 => "Q3_K_M",
        13 => "Q3_K_L",
        14 => "Q4_K_S",
        15 => "Q4_K_M",
        16 => "Q5_K_S",
        17 => "Q5_K_M",
        18 => "Q6_K",
        30 => "BF16",
        _ => "Mixed / other",
    };
    let mut info = ModelInfo {
        name: text(
            &metadata,
            "general.name",
            path.file_stem().and_then(|v| v.to_str()).unwrap_or("Model"),
        ),
        architecture: architecture.clone(),
        quantization: quantization.into(),
        bytes: reader.length,
        version,
        native_context: number(&metadata, &format!("{a}.context_length"), 0),
        layers: u32::try_from(number(&metadata, &format!("{a}.block_count"), 0))?,
        kv_heads: u32::try_from(number(
            &metadata,
            &format!("{a}.attention.head_count_kv"),
            0,
        ))?,
        key_length: u32::try_from(key_length)?,
        value_length: u32::try_from(number(
            &metadata,
            &format!("{a}.attention.value_length"),
            key_length,
        ))?,
        full_attention_interval: u32::try_from(number(
            &metadata,
            &format!("{a}.full_attention_interval"),
            0,
        ))?,
        shards: u32::try_from(number(&metadata, "split.count", 1))?,
        tokenizer: text(&metadata, "tokenizer.ggml.model", "Unknown"),
        has_template: !template.is_empty(),
        reasoning: ["enable_thinking", "reasoning_effort", "<think>"]
            .iter()
            .any(|s| template.contains(s)),
        vision: if metadata.keys().any(|k| k.starts_with("clip.")) {
            "Vision projector metadata detected"
        } else {
            "Unknown; optional matching projector"
        }
        .into(),
        has_ple: metadata.keys().any(|k| k.starts_with(&format!("{a}.ple."))),
        metadata,
        mtp: "Unknown".into(),
        mtp_evidence: "No dependable MTP metadata or tensor evidence.".into(),
        ..Default::default()
    };
    ensure!(
        (1..=100_000).contains(&info.shards),
        "Invalid GGUF shard count"
    );
    let mut ple = 0;
    let mut mtp = false;
    let mut descriptors = count;
    tensors(&mut reader, count, &mut info, &mut ple, &mut mtp)?;
    if info.shards > 1 {
        ensure!(
            number(&info.metadata, "split.no", u64::MAX) == 0,
            "Select shard 00001; keep every shard beside it"
        );
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .context("Invalid model filename")?;
        let pattern = regex::Regex::new(r"(?i)^(.*)-00001-of-(\d{5})\.gguf$")?;
        let captures = pattern
            .captures(filename)
            .context("Split GGUF needs -00001-of-NNNNN.gguf filenames")?;
        ensure!(
            captures[2].parse::<u32>()? == info.shards,
            "Filename shard count disagrees with metadata"
        );
        for index in 1..info.shards {
            let shard = path.with_file_name(format!(
                "{}-{:05}-of-{:05}.gguf",
                &captures[1],
                index + 1,
                info.shards
            ));
            let mut next = Reader::open(&shard).context("A required GGUF shard is missing")?;
            let (next_version, next_count, next_meta) = next.header()?;
            ensure!(
                next_version == version
                    && number(&next_meta, "split.no", u64::MAX) == index as u64
                    && number(&next_meta, "split.count", 0) == info.shards as u64,
                "GGUF shards belong to different groups"
            );
            if let Some(total) = next_meta.get("split.tensors.count") {
                ensure!(
                    info.metadata.get("split.tensors.count") == Some(total),
                    "Inconsistent split tensor count"
                );
            }
            info.has_ple |= next_meta
                .keys()
                .any(|k| k.starts_with(&format!("{a}.ple.")));
            tensors(&mut next, next_count, &mut info, &mut ple, &mut mtp)?;
            descriptors = descriptors
                .checked_add(next_count)
                .context("Shard tensor count overflow")?;
            info.bytes = info
                .bytes
                .checked_add(next.length)
                .context("Model file size overflow")?;
        }
        if let Some(total) = info
            .metadata
            .get("split.tensors.count")
            .and_then(Value::as_u64)
        {
            ensure!(
                total == descriptors,
                "Split tensor count does not match the descriptors"
            );
        }
    }
    info.has_ple |= info.architecture.eq_ignore_ascii_case("qwen4exp") && ple > 0;
    if info.has_ple {
        info.ple_parameters = ple;
    }
    let mtp_key = format!("{a}.nextn_predict_layers");
    if mtp {
        info.mtp = "Supported".into();
        info.mtp_evidence="MTP/nextn tensors detected across the complete model; runtime architecture support is still required.".into();
    } else if info
        .metadata
        .get(&mtp_key)
        .is_some_and(|v| v.as_u64() == Some(0))
    {
        info.mtp = "Unavailable".into();
        info.mtp_evidence = "GGUF explicitly declares zero next-token prediction layers.".into();
    }
    Ok(info)
}
