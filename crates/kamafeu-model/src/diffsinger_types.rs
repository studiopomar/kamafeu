use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionProvider {
    Cpu,
    CoreMl,
}

/// DiffSinger phone input strategy. BRAPA phonetic accepts phones directly in
/// the lyric (with or without spaces); automatic mode treats ordinary lyrics
/// as text and applies the bank language's grapheme mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffSingerPhonemizer {
    Automatic,
    BrapaPhonetic,
}

impl Default for DiffSingerPhonemizer {
    fn default() -> Self {
        Self::Automatic
    }
}

impl Default for ExecutionProvider {
    fn default() -> Self {
        Self::Cpu
    }
}
