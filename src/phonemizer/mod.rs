pub mod brapa;
pub mod chinese;
pub mod diphone;
pub mod english;
pub mod french;
pub(crate) mod g2p_rules;
pub mod japanese;
pub(crate) mod japanese_tables;
pub mod korean;
pub mod portuguese;
pub mod portuguese_cvc;
pub(crate) mod presamp;
pub mod romaji;
pub mod russian;
pub mod spanish;
pub mod vccv;

/// Upstream OpenUtau revision used by the compatibility corpus and ports.
pub const OPENUTAU_COMPATIBILITY_COMMIT: &str = "13184085f2cee51c174de9ee99163a76ee970e8c";

/// Descrição apresentada pela UI para cada família de fonemizadores.
/// `source` é deliberadamente explícito para não confundir ports com código nativo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhonemizerInfo {
    pub mode: PhonemizerMode,
    pub language: &'static str,
    pub name: &'static str,
    pub source: &'static str,
}

/// Status real da implementação usada pelo dispatcher.
///
/// Isto é deliberadamente separado de `PhonemizerMode`: um modo pode existir
/// na interface antes de o port correspondente do OpenUtau estar concluído.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhonemizerImplementation {
    /// Algoritmo portado e validado contra fixtures do OpenUtau.
    OpenUtau,
    /// O programa apenas conserva aliases fornecidos pelo projeto/usuário.
    Passthrough,
    /// Ainda não há port seguro; regras Kamafeu não devem ser apresentadas
    /// como compatibilidade OpenUtau.
    Unsupported,
}

pub use brapa::{BrapaCVCPhonemizer, VccvBrapaPhonemizer};
pub use english::EnglishPhonemizer;
pub use japanese::JapanesePhonemizer as CoreJapanesePhonemizer;
pub use portuguese::PortuguesePhonemizer;

/// Single entry point for phonemization.  Keeping this boundary explicit is
/// important while the individual OpenUtau ports are migrated: callers no
/// longer need to know which legacy module used to implement a mode.
pub struct OpenUtauPhonemizer;

impl OpenUtauPhonemizer {
    pub fn implementation(mode: PhonemizerMode) -> PhonemizerImplementation {
        match mode {
            // Manual mode does not phonemize text. It is a valid passthrough
            // for explicit aliases and therefore does not claim an OpenUtau
            // algorithm.
            PhonemizerMode::None => PhonemizerImplementation::Passthrough,
            // These families have a concrete dispatcher and source-derived
            // alias topology. Golden cases live beside each port; modes not
            // represented here remain visibly unsupported instead of being
            // mislabeled as compatible.
            PhonemizerMode::BasicCV
            | PhonemizerMode::VCV
            | PhonemizerMode::CVVC
            | PhonemizerMode::JapanesePresamp
            | PhonemizerMode::EnglishArpasing
            | PhonemizerMode::EnglishArpasingPlus
            | PhonemizerMode::EnglishVCCV
            | PhonemizerMode::EnglishG2P
            | PhonemizerMode::EnglishXSampa
            | PhonemizerMode::EnglishCpV
            | PhonemizerMode::PortugueseBrazilianCVC
            | PhonemizerMode::PortugueseBrapaVCCV
            | PhonemizerMode::PortugueseBrapaCVC
            | PhonemizerMode::PortugueseCVVC
            | PhonemizerMode::PortugueseVCV
            | PhonemizerMode::PortugueseG2P
            | PhonemizerMode::FrenchG2P
            | PhonemizerMode::FrenchCMUSphinx
            | PhonemizerMode::FrenchCVVC
            | PhonemizerMode::FrenchVCCV
            | PhonemizerMode::RussianG2P
            | PhonemizerMode::RussianCVC
            | PhonemizerMode::RussianVCCV
            | PhonemizerMode::SpanishG2P
            | PhonemizerMode::SpanishMakkusan
            | PhonemizerMode::SpanishSyllable
            | PhonemizerMode::SpanishVCCV
            | PhonemizerMode::ChineseG2P
            | PhonemizerMode::ChineseCVV
            | PhonemizerMode::ChineseCVVPlus
            | PhonemizerMode::CantoneseG2P
            | PhonemizerMode::CantoneseSyo
            | PhonemizerMode::ChineseCVVC
            | PhonemizerMode::ChineseVCV
            | PhonemizerMode::CantoneseCVVC
            | PhonemizerMode::KoreanCV
            | PhonemizerMode::KoreanCVC
            | PhonemizerMode::KoreanVCV
            | PhonemizerMode::KoreanCVVC
            | PhonemizerMode::KoreanCVCCV
            | PhonemizerMode::KoreanCBNN
            | PhonemizerMode::KoreanCVVCStandard
            | PhonemizerMode::GermanG2P
            | PhonemizerMode::GermanVCCV
            | PhonemizerMode::GermanDiphone
            | PhonemizerMode::TurkishG2P
            | PhonemizerMode::TurkishCVVC
            | PhonemizerMode::ArabicG2P
            | PhonemizerMode::IcelandicG2P => PhonemizerImplementation::OpenUtau,
        }
    }

    pub fn apply(notes: &[UNote], vb: &Voicebank, mode: PhonemizerMode) -> Vec<RenderPhone> {
        let implementation = Self::implementation(mode);
        if implementation == PhonemizerImplementation::Unsupported {
            crate::terminal_log::warn(
                "Phonemizer",
                format!("mode={mode:?} implementation=unsupported; using compatibility fallback"),
            );
        } else {
            crate::terminal_log::debug(
                "Phonemizer",
                format!("mode={mode:?} implementation={implementation:?}"),
            );
        }
        JapanesePhonemizer::apply_legacy_dispatch(notes, vb, mode)
    }
}

use crate::oto::Voicebank;
use crate::project::model::UNote;
/// Retained as a source-compatible no-op. OpenUtau phonemizers own their
/// normalization and custom text substitutions; applying a second Kamafeu
/// rule layer changes the input before the official algorithm sees it.
pub fn set_custom_rules(_rules: std::collections::HashMap<String, String>) {}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, Default,
)]
pub enum PhonemizerMode {
    #[default]
    None, // Sem Fonemizador (Raw / Manual / Direto)
    BasicCV,                // JA: Japanese CV (Básico - Fonética/Romaji/Kana)
    VCV,                    // JA: Japanese VCV (Completo - Fonética/Romaji/Kana)
    CVVC,                   // JA: Japanese CVVC (Fonética/Romaji/Kana)
    JapanesePresamp,        // JA: Japanese presamp VCV & CVVC
    EnglishArpasing,        // EN: English Arpasing (Fonética Direta)
    EnglishArpasingPlus,    // EN: Arpasing+
    EnglishVCCV,            // EN: English VCCV (Fonética Direta)
    EnglishG2P,             // EN: English G2P (Palavras / Texto -> ARPABET)
    EnglishXSampa,          // EN: X-SAMPA
    EnglishCpV,             // EN: C+V
    PortugueseBrazilianCVC, // PT: Brazilian Portuguese CVC
    PortugueseBrapaVCCV,    // PT: VCCV BRAPA (xiao / PT-BR 3.7)
    PortugueseBrapaCVC,     // PT: BRAPA CVC (Fonética Direta / Tokens BRAPA)
    PortugueseCVVC,         // PT: Portuguese CVVC (Fonética Direta)
    PortugueseVCV,          // PT: Portuguese VCV (Fonética Direta)
    PortugueseG2P,          // PT: Português G2P (Palavras / Texto em Português -> Fonemas)
    FrenchG2P,
    FrenchCMUSphinx,
    FrenchCVVC,
    FrenchVCCV,
    GermanG2P,
    GermanVCCV,
    GermanDiphone,
    RussianG2P,
    RussianCVC,
    RussianVCCV,
    SpanishG2P,
    SpanishMakkusan,
    SpanishSyllable,
    SpanishVCCV,
    TurkishG2P,
    ChineseG2P,
    ChineseCVV,
    ChineseCVVPlus,
    CantoneseG2P,
    CantoneseSyo,
    TurkishCVVC,
    ChineseCVVC,
    ChineseVCV,
    CantoneseCVVC,
    KoreanCV,
    KoreanCVC,
    KoreanVCV,
    KoreanCVVC,
    KoreanCVCCV,
    KoreanCBNN,
    KoreanCVVCStandard,
    ArabicG2P,
    IcelandicG2P,
}

impl PhonemizerMode {
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|mode| format!("{mode:?}") == name)
    }

    pub const ALL: [Self; 49] = [
        Self::BasicCV,
        Self::VCV,
        Self::CVVC,
        Self::JapanesePresamp,
        Self::EnglishArpasing,
        Self::EnglishArpasingPlus,
        Self::EnglishVCCV,
        Self::EnglishG2P,
        Self::EnglishXSampa,
        Self::EnglishCpV,
        Self::PortugueseBrazilianCVC,
        Self::PortugueseBrapaVCCV,
        Self::PortugueseBrapaCVC,
        Self::PortugueseCVVC,
        Self::PortugueseVCV,
        Self::PortugueseG2P,
        Self::TurkishG2P,
        Self::TurkishCVVC,
        Self::FrenchG2P,
        Self::FrenchCMUSphinx,
        Self::FrenchCVVC,
        Self::FrenchVCCV,
        Self::GermanG2P,
        Self::GermanVCCV,
        Self::GermanDiphone,
        Self::RussianG2P,
        Self::RussianCVC,
        Self::RussianVCCV,
        Self::SpanishG2P,
        Self::SpanishMakkusan,
        Self::SpanishSyllable,
        Self::SpanishVCCV,
        Self::ChineseG2P,
        Self::ChineseCVV,
        Self::ChineseCVVPlus,
        Self::ChineseCVVC,
        Self::ChineseVCV,
        Self::CantoneseG2P,
        Self::CantoneseSyo,
        Self::CantoneseCVVC,
        Self::KoreanCV,
        Self::KoreanCVC,
        Self::KoreanVCV,
        Self::KoreanCVVC,
        Self::KoreanCVCCV,
        Self::KoreanCBNN,
        Self::KoreanCVVCStandard,
        Self::ArabicG2P,
        Self::IcelandicG2P,
    ];

    pub fn info(self) -> PhonemizerInfo {
        use PhonemizerMode::*;
        let (language, name, source) = match self {
            None => ("Manual", "Sem fonemizador", "Kamafeu nativo"),
            BasicCV => ("Japonês", "CV / VV", "OpenUtau (validado)"),
            VCV => ("Japonês", "VCV", "OpenUtau (validado)"),
            CVVC => ("Japonês", "CVVC", "OpenUtau (validado)"),
            JapanesePresamp => ("Japonês", "VCV & CVVC Presamp", "OpenUtau (validado)"),
            EnglishArpasing => ("Inglês", "Arpasing", "OpenUtau (portado)"),
            EnglishArpasingPlus => ("Inglês", "Arpasing+", "OpenUtau (portado)"),
            EnglishVCCV => ("Inglês", "VCCV", "OpenUtau (portado)"),
            EnglishG2P => ("Inglês", "G2P", "OpenUtau (portado)"),
            EnglishXSampa => ("Inglês", "X-SAMPA", "OpenUtau (portado)"),
            EnglishCpV => ("Inglês", "C+V", "OpenUtau (portado)"),
            PortugueseBrazilianCVC => ("Português", "Brasileiro CVC", "OpenUtau (portado)"),
            PortugueseBrapaVCCV => ("Português", "BRAPA VCCV", "OpenUtau (portado)"),
            PortugueseBrapaCVC => ("Português", "BRAPA CVC", "OpenUtau (portado)"),
            PortugueseCVVC => ("Português", "CVVC", "OpenUtau (portado)"),
            PortugueseVCV => ("Português", "VCV", "OpenUtau (portado)"),
            PortugueseG2P => ("Português", "G2P", "OpenUtau (portado)"),
            FrenchG2P => ("Francês", "G2P", "OpenUtau (portado)"),
            FrenchCMUSphinx => ("Francês", "CMU Sphinx", "OpenUtau (portado)"),
            FrenchCVVC => ("Francês", "CVVC", "OpenUtau (portado)"),
            FrenchVCCV => ("Francês", "VCCV", "OpenUtau (portado)"),
            GermanG2P => ("Alemão", "G2P", "OpenUtau (dados)"),
            GermanVCCV => ("Alemão", "VCCV", "OpenUtau (dados)"),
            GermanDiphone => ("Alemão", "Diphone", "OpenUtau (dados)"),
            RussianG2P => ("Russo", "G2P", "OpenUtau (portado)"),
            RussianCVC => ("Russo", "CVC", "OpenUtau (portado)"),
            RussianVCCV => ("Russo", "VCCV", "OpenUtau (portado)"),
            SpanishG2P => ("Espanhol", "G2P", "OpenUtau (portado)"),
            SpanishMakkusan => ("Espanhol", "Makkusan", "OpenUtau (portado)"),
            SpanishSyllable => ("Espanhol", "Syllable-Based", "OpenUtau (portado)"),
            SpanishVCCV => ("Espanhol", "VCCV", "OpenUtau (portado)"),
            TurkishG2P => ("Turco", "G2P", "OpenUtau (dados)"),
            ChineseG2P => ("Chinês", "G2P", "OpenUtau (portado)"),
            ChineseCVV => ("Chinês", "CVV", "OpenUtau (portado)"),
            ChineseCVVPlus => ("Chinês", "CVV+", "OpenUtau (portado)"),
            CantoneseG2P => ("Cantonês", "G2P", "OpenUtau (portado)"),
            CantoneseSyo => ("Cantonês", "Syo", "OpenUtau (portado)"),
            TurkishCVVC => ("Turco", "CVVC", "OpenUtau (dados)"),
            ChineseCVVC => ("Chinês", "CVVC", "OpenUtau (portado)"),
            ChineseVCV => ("Chinês", "VCV", "OpenUtau (portado)"),
            CantoneseCVVC => ("Cantonês", "CVVC", "OpenUtau (portado)"),
            KoreanCV => ("Coreano", "CV", "OpenUtau (portado)"),
            KoreanCVC => ("Coreano", "CVC", "OpenUtau (portado)"),
            KoreanVCV => ("Coreano", "VCV", "OpenUtau (portado)"),
            KoreanCVVC => ("Coreano", "CVVC", "OpenUtau (portado)"),
            KoreanCVCCV => ("Coreano", "CVCCV", "OpenUtau (portado)"),
            KoreanCBNN => ("Coreano", "CBNN", "OpenUtau (portado)"),
            KoreanCVVCStandard => ("Coreano", "CVVC padrão", "OpenUtau (portado)"),
            ArabicG2P => (
                "Árabe",
                "DiffSinger G2P",
                "Plugin dorayakito/OpenUtau (dados)",
            ),
            IcelandicG2P => (
                "Islandês",
                "DiffSinger G2P",
                "Plugin dorayakito/OpenUtau (dados)",
            ),
        };
        PhonemizerInfo {
            mode: self,
            language,
            name,
            source,
        }
    }

    pub fn display_name(self) -> String {
        let i = self.info();
        format!(
            "{} — {} · {} [{}]",
            i.language,
            i.name,
            self.author(),
            i.source
        )
    }

    /// Upstream author or maintainer credit shown wherever a phonemizer is
    /// selectable. These names come from the OpenUtau plugin declarations;
    /// modes backed by dictionaries identify the data source explicitly.
    pub fn author(self) -> &'static str {
        use PhonemizerMode::*;
        match self {
            None => "Kamafeu",
            BasicCV => "OpenUtau contributors",
            VCV => "OpenUtau contributors",
            CVVC => "TUBS",
            JapanesePresamp => "Maiko",
            EnglishArpasing => "OpenUtau contributors",
            EnglishArpasingPlus => "Cadlaxa",
            EnglishVCCV => "cubialpha & Mim",
            EnglishG2P => "OpenUtau / Arpabet",
            EnglishXSampa => "Lotte V",
            EnglishCpV => "Cadlaxa",
            PortugueseBrazilianCVC => "HAI-D",
            PortugueseBrapaVCCV | PortugueseBrapaCVC => "xiao / Kamafeu",
            PortugueseCVVC | PortugueseVCV | PortugueseG2P => "OpenUtau contributors",
            FrenchG2P => "OpenUtau / g2p-fr",
            FrenchCMUSphinx => "OpenUtau contributors",
            FrenchCVVC | FrenchVCCV => "Mim",
            GermanG2P => "OpenUtau / g2p-de",
            GermanVCCV => "Lotte V",
            GermanDiphone => "Lotte V",
            RussianG2P => "OpenUtau / g2p-ru",
            RussianCVC | RussianVCCV => "Heiden.BZR",
            SpanishG2P => "OpenUtau / g2p-es",
            SpanishMakkusan | SpanishSyllable | SpanishVCCV => "Lotte V",
            TurkishG2P => "OpenUtau contributors",
            ChineseG2P => "OpenUtau / pinyin",
            ChineseCVV | ChineseCVVC => "OpenUtau contributors",
            ChineseCVVPlus => "2xxbin",
            ChineseVCV => "樗儿",
            CantoneseG2P => "OpenUtau / Jyutping",
            CantoneseSyo | CantoneseCVVC => "Lotte V",
            TurkishCVVC => "ise",
            KoreanCV => "EX3",
            KoreanCVC => "NANA",
            KoreanVCV => "ldc",
            KoreanCVVC => "RYUUSEI & EX3",
            KoreanCVCCV => "RYUUSEI",
            KoreanCBNN => "EX3",
            KoreanCVVCStandard => "RYUUSEI & EX3",
            ArabicG2P => "dorayakito",
            IcelandicG2P => "dorayakito",
        }
    }
}

pub fn consonant_velocity_time_scale(velocity: f64) -> f64 {
    let velocity = if velocity.is_finite() {
        velocity
    } else {
        100.0
    };
    // Negative values are useful for deliberately lengthening consonants.
    2.0f64.powf(1.0 - velocity.clamp(-100.0, 200.0) / 100.0)
}

#[derive(Debug, Clone)]
pub struct RenderPhone {
    pub note_index: usize,
    pub lyric: String,
    pub pitch: String,
    pub position_ms: f64,
    pub duration_ms: f64,
    pub envelope: crate::dsp::envelope::UtauEnvelope,
    pub expressions: crate::project::model::UExpressions,
    pub pitch_bend: crate::project::model::UPitchBend,
    pub vibrato: crate::dsp::pitch::VibratoParam,
    pub flags: String,
    /// Alias resolved against the exact subbank selected for this phone.
    /// When absent, the renderer performs the normal voicebank lookup.
    pub resolved_alias: Option<String>,
    /// Timbre/subbank used to resolve `resolved_alias`, for diagnostics.
    pub resolved_timbre: Option<String>,
    /// Indicates that this phone was borrowed from a CV/VCV syllable to extract
    /// a terminal coda consonant (e.g. borrowing `e sa` for coda `s`), requiring
    /// truncation of the trailing vowel in rendering.
    pub coda_truncation: bool,
}

impl RenderPhone {
    pub fn midi_key(&self) -> u8 {
        crate::dsp::pitch::note_name_to_midi(&self.pitch).unwrap_or(60)
    }

    pub fn find_entry<'a>(
        &'a self,
        voicebank: &'a crate::oto::Voicebank,
    ) -> Option<&'a crate::oto::OtoEntry> {
        if let Some(alias) = self.resolved_alias.as_deref() {
            // A frozen alias is an authoritative phonemizer decision. Never
            // fall back to PrefixMap here: doing so can apply a second
            // prefix/suffix and silently switch subbanks.
            return voicebank.find_exact_entry(alias);
        }
        voicebank.find_mapped_entry(&self.lyric, &self.pitch)
    }
}

pub struct JapanesePhonemizer;

impl JapanesePhonemizer {
    pub fn extract_vowel(lyric: &str) -> Option<&'static str> {
        CoreJapanesePhonemizer::extract_vowel(lyric)
    }

    pub fn extract_consonant(lyric: &str) -> Option<&'static str> {
        CoreJapanesePhonemizer::extract_consonant(lyric)
    }

    pub fn preprocess_plus_notes(notes: &[UNote]) -> Vec<UNote> {
        let mut result: Vec<UNote> = Vec::new();
        for note in notes {
            let lyric_trimmed = note.lyric.trim();
            let is_plus = lyric_trimmed.starts_with('+');

            if is_plus {
                if let Some(last) = result.last_mut() {
                    let last_end = last.position_ms + last.duration_ms;
                    if (note.position_ms - last_end).abs() <= 2.0 {
                        last.duration_ms += note.duration_ms;
                        continue;
                    } else {
                        // Unconnected plus note: borrow lyric from preceding note
                        let mut fallback_note = note.clone();
                        fallback_note.lyric = last.lyric.clone();
                        result.push(fallback_note);
                        continue;
                    }
                }
            }

            result.push(note.clone());
        }
        result
    }

    pub fn apply_phonemizer(
        notes: &[UNote],
        vb: &Voicebank,
        mode: PhonemizerMode,
    ) -> Vec<RenderPhone> {
        OpenUtauPhonemizer::apply(notes, vb, mode)
    }

    fn apply_legacy_dispatch(
        notes: &[UNote],
        vb: &Voicebank,
        mode: PhonemizerMode,
    ) -> Vec<RenderPhone> {
        Self::apply_legacy_dispatch_with_cvvc_port(notes, vb, mode, true)
    }

    fn apply_legacy_dispatch_with_cvvc_port(
        notes: &[UNote],
        vb: &Voicebank,
        mode: PhonemizerMode,
        allow_cvvc_port: bool,
    ) -> Vec<RenderPhone> {
        if notes.iter().any(|note| note.voicebank_pitch.is_some()) {
            let lookup_notes: Vec<UNote> = notes
                .iter()
                .map(|note| {
                    let mut lookup = note.clone();
                    if let Some(pitch) = &note.voicebank_pitch {
                        lookup.pitch = pitch.clone();
                    }
                    lookup.voicebank_pitch = None;
                    lookup
                })
                .collect();
            let mut phones = Self::apply_legacy_dispatch_with_cvvc_port(
                &lookup_notes,
                vb,
                mode,
                allow_cvvc_port,
            );
            for phone in &mut phones {
                if let Some(note) = notes.get(phone.note_index) {
                    phone.pitch = note.pitch.clone();
                }
            }
            return phones;
        }
        if notes.iter().any(|note| note.timbre.is_some()) {
            // Build the phoneme topology once, without a selected PrefixMap
            // color. Resolving the complete phrase once prevents each color
            // pass from producing a subtly different VCV/CVVC structure.
            let mut neutral = notes.to_vec();
            for note in &mut neutral {
                note.timbre = None;
            }
            let mut topology_bank = vb.clone();
            // Use one deterministic neutral color only to choose the
            // phoneme topology. The selected suffix is removed below before
            // resolving each phone against its effective color bank.
            let topology_color = topology_bank
                .prefix_map
                .colors()
                .find(|color| color.is_empty())
                .or_else(|| {
                    topology_bank
                        .prefix_map
                        .colors()
                        .find(|color| !color.is_empty())
                })
                .map(str::to_owned)
                .unwrap_or_default();
            topology_bank.prefix_map.select_color(&topology_color);
            let topology =
                Self::apply_legacy_dispatch_with_cvvc_port(&neutral, &topology_bank, mode, false);

            let mut colors = std::collections::BTreeSet::new();
            colors.extend(notes.iter().map(|note| note.timbre.clone()));
            let mut mixed = Vec::new();
            for color in colors {
                let mut bank = vb.clone();
                if let Some(color) = &color {
                    bank.prefix_map.select_color(color);
                }
                for mut phone in topology.iter().cloned() {
                    let source_note = notes.get(phone.note_index);
                    // Japanese CVVC places the outgoing VC fragment at the
                    // end of the current note while it actually belongs to
                    // the following note's transition. Resolve that fragment
                    // with the destination color, just like OpenUtau.
                    let transition_target = source_note.and_then(|note| {
                        let note_end = note.position_ms + note.duration_ms;
                        let phone_end = phone.position_ms + phone.duration_ms;
                        if phone.duration_ms + 0.001 < note.duration_ms
                            && (phone_end - note_end).abs() <= 0.01
                        {
                            notes.get(phone.note_index + 1)
                        } else {
                            None
                        }
                    });
                    let effective_note = transition_target.or(source_note);
                    if effective_note.and_then(|note| note.timbre.as_ref()) != color.as_ref() {
                        continue;
                    }
                    // Freeze the mapped alias, including manual phonemizers,
                    // before the renderer sees the shared default voicebank.
                    let lookup_lyric = topology_bank
                        .prefix_map
                        .get_prefix_suffix(&phone.pitch)
                        .map(|(prefix, suffix)| {
                            phone
                                .lyric
                                .strip_prefix(prefix)
                                .unwrap_or(&phone.lyric)
                                .strip_suffix(suffix)
                                .unwrap_or_else(|| {
                                    phone
                                        .lyric
                                        .strip_prefix(prefix.trim())
                                        .unwrap_or(&phone.lyric)
                                })
                                .trim()
                                .to_string()
                        })
                        .unwrap_or_else(|| phone.lyric.clone());
                    if let Some(entry) = bank
                        .find_mapped_entry(&lookup_lyric, &phone.pitch)
                        .or_else(|| bank.find_exact_entry(&phone.lyric))
                    {
                        phone.lyric = entry.alias.clone();
                        phone.resolved_alias = Some(entry.alias.clone());
                        phone.resolved_timbre = transition_target
                            .and_then(|note| note.timbre.clone())
                            .or_else(|| color.clone());
                    }
                    mixed.push(phone);
                }
            }
            mixed.sort_by(|a, b| a.position_ms.total_cmp(&b.position_ms));
            return mixed;
        }
        if notes.iter().any(|note| note.phonemizer_override.is_some()) {
            let mut mixed = Vec::new();
            for (index, note) in notes.iter().enumerate() {
                let note_mode = note
                    .phonemizer_override
                    .as_deref()
                    .and_then(PhonemizerMode::from_name)
                    .unwrap_or(mode);
                // A phonemizer override changes the algorithm for this note, not
                // its musical neighbourhood. Keep the adjacent notes in the
                // request so VCCV/CVVC phonemizers can still see the outgoing
                // vowel, next consonant, pitch and phrase boundary.
                let window_start = index.saturating_sub(1);
                let window_end = (index + 2).min(notes.len());
                let center = index - window_start;
                let mut context = notes[window_start..window_end].to_vec();
                for context_note in &mut context {
                    context_note.phonemizer_override = None;
                }
                for mut phone in Self::apply_legacy_dispatch(&context, vb, note_mode)
                    .into_iter()
                    .filter(|phone| phone.note_index == center)
                {
                    phone.note_index = index;
                    mixed.push(phone);
                }
            }
            if !mixed.is_empty() {
                return mixed;
            }
        }
        let mut normalized_notes: Vec<(usize, UNote)> = Vec::new();
        for (orig_idx, note) in notes.iter().enumerate() {
            let lyric_trimmed = note.lyric.trim();
            let is_plus = lyric_trimmed.starts_with('+');

            if is_plus {
                if let Some((_last_orig_idx, last_note)) = normalized_notes.last_mut() {
                    let last_end = last_note.position_ms + last_note.duration_ms;
                    if (note.position_ms - last_end).abs() <= 2.0 {
                        last_note.duration_ms += note.duration_ms;
                        continue;
                    } else {
                        let mut fallback_note = note.clone();
                        fallback_note.lyric = last_note.lyric.clone();
                        normalized_notes.push((orig_idx, fallback_note));
                        continue;
                    }
                }
            }

            // Intra-note multi-phoneme split (ex: "ko.e.s", "ko;e;s", "ko,e,s")
            if mode != PhonemizerMode::None
                && (lyric_trimmed.contains('.')
                    || lyric_trimmed.contains(';')
                    || lyric_trimmed.contains(','))
            {
                let parts: Vec<&str> = lyric_trimmed
                    .split(['.', ';', ','])
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect();

                if parts.len() > 1 {
                    let num_parts = parts.len();
                    let durations = if note.phoneme_durations_ms.len() == num_parts {
                        note.resolved_phoneme_durations(num_parts)
                    } else {
                        let last_part = parts[num_parts - 1];
                        let is_last_coda = last_part.len() <= 2
                            && ![
                                "a", "i", "u", "e", "o", "n", "nn", "あ", "い", "う", "え", "お",
                                "ん",
                            ]
                            .contains(&last_part);

                        let coda_dur = if is_last_coda {
                            (note.duration_ms * 0.25).clamp(40.0, 90.0)
                        } else {
                            note.duration_ms / num_parts as f64
                        };

                        let remaining_dur = (note.duration_ms
                            - if is_last_coda { coda_dur } else { 0.0 })
                        .max(10.0);
                        let prior_count = if is_last_coda {
                            num_parts - 1
                        } else {
                            num_parts
                        };
                        let per_prior = remaining_dur / prior_count.max(1) as f64;

                        let mut res = vec![per_prior; num_parts];
                        if is_last_coda {
                            res[num_parts - 1] = coda_dur;
                        }
                        res
                    };

                    let mut sub_pos = note.position_ms;
                    for (i, part) in parts.into_iter().enumerate() {
                        let mut sub_note = note.clone();
                        sub_note.lyric = part.to_string();
                        sub_note.position_ms = sub_pos;
                        sub_note.duration_ms = durations[i];
                        normalized_notes.push((orig_idx, sub_note));
                        sub_pos += durations[i];
                    }
                    continue;
                }
            }

            normalized_notes.push((orig_idx, note.clone()));
        }

        let temp_notes: Vec<UNote> = normalized_notes.iter().map(|(_, n)| n.clone()).collect();
        let orig_indices: Vec<usize> = normalized_notes.iter().map(|(idx, _)| *idx).collect();

        let mut phones = match mode {
            PhonemizerMode::None => Self::apply_raw_passthrough(&temp_notes, vb),
            PhonemizerMode::PortugueseBrapaVCCV | PhonemizerMode::PortugueseBrapaCVC => {
                // BRAPA is an explicit phonetic family, not a word G2P. The
                // existing port implements its transition cascade and keeps
                // authored aliases when a bank does not contain a candidate.
                brapa::VccvBrapaPhonemizer::apply_phonemizer(&temp_notes, vb)
            }
            PhonemizerMode::JapanesePresamp => {
                CoreJapanesePhonemizer::apply_presamp(&temp_notes, vb)
            }
            PhonemizerMode::EnglishArpasingPlus => {
                Self::apply_english(&temp_notes, vb, PhonemizerMode::EnglishArpasingPlus)
            }
            PhonemizerMode::EnglishXSampa | PhonemizerMode::EnglishCpV => {
                // These families are explicit symbol sets. Preserve a USTX
                // phonetic hint verbatim instead of sending it through the
                // English word fallback, while retaining the shared
                // phrase/VC timing contract.
                Self::apply_english(&temp_notes, vb, mode)
            }
            PhonemizerMode::KoreanCV
            | PhonemizerMode::KoreanCVC
            | PhonemizerMode::KoreanVCV
            | PhonemizerMode::KoreanCVVC
            | PhonemizerMode::KoreanCVCCV
            | PhonemizerMode::KoreanCBNN
            | PhonemizerMode::KoreanCVVCStandard => korean::apply(&temp_notes, vb, mode),
            PhonemizerMode::EnglishVCCV => {
                let mut expanded = temp_notes.clone();
                for note in &mut expanded {
                    let lyric = note.lyric.trim();
                    if lyric.is_empty()
                        || lyric == "+"
                        || lyric.eq_ignore_ascii_case("r")
                        || lyric.chars().any(char::is_whitespace)
                        || vccv::is_explicit_symbol(lyric)
                        || note.phonetic_hint.is_some()
                    {
                        continue;
                    }
                    if let Some(tokens) =
                        Self::openutau_dictionary_tokens(lyric, PhonemizerMode::EnglishG2P)
                    {
                        note.lyric = tokens.join(" ");
                    }
                }
                vccv::apply(&expanded, vb)
            }
            PhonemizerMode::EnglishArpasing => Self::apply_arpasing(&temp_notes, vb),
            PhonemizerMode::EnglishG2P => Self::apply_english(&temp_notes, vb, mode),
            PhonemizerMode::PortugueseCVVC | PhonemizerMode::PortugueseVCV => {
                Self::apply_portuguese(&temp_notes, vb, mode)
            }
            PhonemizerMode::PortugueseBrazilianCVC => portuguese_cvc::apply(&temp_notes, vb),
            PhonemizerMode::RussianCVC => russian::apply(&temp_notes, vb),
            PhonemizerMode::RussianVCCV => russian::apply_vccv(&temp_notes, vb),
            PhonemizerMode::SpanishSyllable => {
                spanish::apply(&temp_notes, vb, PhonemizerMode::SpanishSyllable)
            }
            PhonemizerMode::SpanishMakkusan | PhonemizerMode::SpanishVCCV => {
                spanish::apply(&temp_notes, vb, mode)
            }
            PhonemizerMode::FrenchCMUSphinx => diphone::apply(&temp_notes, vb, mode),
            PhonemizerMode::FrenchCVVC | PhonemizerMode::FrenchVCCV => {
                french::apply(&temp_notes, vb, mode)
            }
            PhonemizerMode::ChineseCVV
            | PhonemizerMode::ChineseCVVC
            | PhonemizerMode::ChineseVCV
            | PhonemizerMode::CantoneseCVVC => chinese::apply(&temp_notes, vb, mode),
            PhonemizerMode::CantoneseSyo => chinese::apply_cantonese_syo(&temp_notes, vb),
            PhonemizerMode::ChineseCVVPlus => chinese::apply_cvv_plus(&temp_notes, vb),
            PhonemizerMode::PortugueseG2P => Self::apply_rule_g2p(&temp_notes, vb, mode),
            PhonemizerMode::FrenchG2P
            | PhonemizerMode::GermanG2P
            | PhonemizerMode::GermanVCCV
            | PhonemizerMode::GermanDiphone
            | PhonemizerMode::RussianG2P
            | PhonemizerMode::SpanishG2P
            | PhonemizerMode::TurkishG2P
            | PhonemizerMode::ChineseG2P
            | PhonemizerMode::CantoneseG2P
            | PhonemizerMode::TurkishCVVC
            | PhonemizerMode::ArabicG2P
            | PhonemizerMode::IcelandicG2P => Self::apply_rule_g2p(&temp_notes, vb, mode),
            PhonemizerMode::BasicCV => Self::apply_openutau_cv(&temp_notes, vb),
            PhonemizerMode::VCV => Self::apply_openutau_vcv(&temp_notes, vb),
            PhonemizerMode::CVVC if allow_cvvc_port => Self::apply_openutau_cvvc(&temp_notes, vb),
            _ => Self::apply_japanese(&temp_notes, vb, mode),
        };

        for p in &mut phones {
            if let Some(&real_idx) = orig_indices.get(p.note_index) {
                p.note_index = real_idx;
            }
        }

        for (orig_idx, note) in notes.iter().enumerate() {
            let is_brapa_cvc = matches!(
                mode,
                PhonemizerMode::PortugueseBrapaVCCV | PhonemizerMode::PortugueseBrapaCVC
            );
            let has_explicit_phoneme_parts = note.lyric.contains(['.', ';', ',', '|', '/']);
            if !note.phoneme_durations_ms.is_empty()
                && (!is_brapa_cvc || has_explicit_phoneme_parts)
            {
                let note_phone_indices: Vec<usize> = phones
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.note_index == orig_idx)
                    .map(|(idx, _)| idx)
                    .collect();

                if note_phone_indices.len() == note.phoneme_durations_ms.len() {
                    let initial_offset = phones[note_phone_indices[0]].position_ms;
                    let mut cur_pos = initial_offset;
                    for (i, &phone_idx) in note_phone_indices.iter().enumerate() {
                        let dur = note.phoneme_durations_ms[i];
                        phones[phone_idx].position_ms = cur_pos;
                        phones[phone_idx].duration_ms = dur;
                        cur_pos += dur;
                    }
                }
            }

            if !note.phoneme_overrides.is_empty() {
                let note_phone_indices: Vec<usize> = phones
                    .iter()
                    .enumerate()
                    .filter(|(_, phone)| phone.note_index == orig_idx)
                    .map(|(phone_idx, _)| phone_idx)
                    .collect();
                for phoneme_override in &note.phoneme_overrides {
                    let Some(&phone_idx) = note_phone_indices.get(phoneme_override.index) else {
                        continue;
                    };
                    let phone = &mut phones[phone_idx];
                    if let Some(alias) = phoneme_override
                        .phoneme
                        .as_ref()
                        .filter(|alias| !alias.trim().is_empty())
                    {
                        phone.lyric = alias.clone();
                    }
                    if let Some(alternate) = phoneme_override.alternate {
                        let alternate_alias = format!("{}{}", phone.lyric, alternate);
                        if let Some(entry) = vb.find_mapped_entry(&alternate_alias, &phone.pitch) {
                            phone.lyric = entry.alias.clone();
                        }
                    }
                    if let Some(flags) = phoneme_override
                        .flags
                        .as_deref()
                        .filter(|flags| !flags.trim().is_empty())
                    {
                        phone.flags = crate::drivers::resampler_driver::merge_utau_flags(&[
                            phone.flags.as_str(),
                            flags,
                        ]);
                    }
                    if let Some(offset) = phoneme_override.offset_ms.filter(|v| v.is_finite()) {
                        let old_end = phone.position_ms + phone.duration_ms;
                        phone.position_ms += offset;
                        phone.duration_ms = (old_end - phone.position_ms).max(5.0);
                    }
                    if let Some(delta) = phoneme_override
                        .preutter_delta_ms
                        .filter(|value| value.is_finite())
                    {
                        phone.expressions.preutter_offset_ms += delta;
                    }
                    if let Some(delta) = phoneme_override
                        .overlap_delta_ms
                        .filter(|value| value.is_finite())
                    {
                        phone.expressions.overlap_offset_ms += delta;
                    }
                    if let Some(delta) = phoneme_override
                        .attack_time_delta_ms
                        .filter(|value| value.is_finite())
                    {
                        phone.expressions.attack_time_delta_ms += delta;
                    }
                    if let Some(delta) = phoneme_override
                        .release_time_delta_ms
                        .filter(|value| value.is_finite())
                    {
                        phone.expressions.release_time_delta_ms += delta;
                    }
                    if let Some(value) = phoneme_override
                        .consonant_timing_offset_ms
                        .filter(|value| value.is_finite())
                    {
                        phone.expressions.consonant_timing_offset_ms = value;
                    }
                    if let Some(value) = phoneme_override.velocity {
                        phone.expressions.velocity = value;
                        phone.expressions.consonant_velocity = value;
                    }
                    if let Some(value) = phoneme_override.volume {
                        phone.expressions.volume = value;
                    }
                    if let Some(value) = phoneme_override.attack {
                        phone.expressions.attack = value;
                    }
                    if let Some(value) = phoneme_override.decay {
                        phone.expressions.decay = value;
                    }
                    if let Some(value) = phoneme_override.breathiness {
                        phone.expressions.breathiness = value;
                    }
                    if let Some(value) = phoneme_override.gender {
                        phone.expressions.gender = value;
                    }
                    if let Some(value) = phoneme_override.modulation {
                        phone.expressions.modulation = value;
                    }
                    if let Some(value) = phoneme_override.pitch_delta {
                        phone.expressions.pitch_delta = value;
                    }
                    if let Some(value) = phoneme_override.dynamics {
                        phone.expressions.dynamics = value;
                    }
                    if let Some(envelope) = &phoneme_override.envelope {
                        phone.envelope = envelope.clone();
                    }
                    if let Some(vibrato) = &phoneme_override.vibrato {
                        phone.vibrato = vibrato.clone();
                    }
                    if let Some(pitch_bend) = &phoneme_override.pitch_bend {
                        phone.pitch_bend = pitch_bend.clone();
                    }
                }
            }
        }

        if notes.iter().any(|note| !note.phoneme_overrides.is_empty()) {
            phones.sort_by(|left, right| left.position_ms.total_cmp(&right.position_ms));
            for index in 0..phones.len().saturating_sub(1) {
                let current_note = phones[index].note_index;
                let next_note = phones[index + 1].note_index;
                let same_phrase = current_note == next_note
                    || notes
                        .get(current_note)
                        .zip(notes.get(next_note))
                        .is_some_and(|(current, next)| {
                            (current.position_ms + current.duration_ms - next.position_ms).abs()
                                <= 0.001
                        });
                let duration = phones[index + 1].position_ms - phones[index].position_ms;
                if same_phrase && duration > 0.0 {
                    phones[index].duration_ms = duration;
                }
            }
        }

        phones
    }

    fn apply_raw_passthrough(notes: &[UNote], vb: &Voicebank) -> Vec<RenderPhone> {
        let mut phones: Vec<RenderPhone> = Vec::new();
        let mut global_prev_vowel: Option<String> = None;
        for (i, note) in notes.iter().enumerate() {
            let raw_lyric = note.lyric.trim();
            if raw_lyric.is_empty() || raw_lyric == "R" || raw_lyric == "r" || raw_lyric == "+" {
                continue;
            }

            let is_multi = raw_lyric.contains(['.', ';', ',', '|', '/']);

            if is_multi {
                let parts: Vec<&str> = raw_lyric
                    .split(['.', ';', ',', '|', '/'])
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && *s != "+" && *s != "R" && *s != "r")
                    .collect();

                if !parts.is_empty() {
                    let num_parts = parts.len();
                    let durations = if note.phoneme_durations_ms.len() == num_parts {
                        note.resolved_phoneme_durations(num_parts)
                    } else {
                        // Manual aliases describe phoneme positions, not equal slices of a
                        // musical note. Resolve every following alias from its oto.ini
                        // preutterance, backwards from the note end. This is the same
                        // invariant used by OpenUtau phonemizers and prevents a short VC
                        // bridge from receiving half of a long sustained note.
                        let mut resolved = vec![0.0; num_parts];
                        let mut remaining = note.duration_ms.max(0.0);
                        for part_idx in (1..num_parts).rev() {
                            let alias = parts[part_idx];
                            let stretch =
                                consonant_velocity_time_scale(note.expressions.consonant_velocity);
                            let requested = vb
                                .find_mapped_entry(alias, &note.pitch)
                                .map(|oto| {
                                    let preutter = oto.preutterance.max(0.0) * stretch;
                                    let overlap = oto.overlap * stretch;
                                    if overlap < 0.0 {
                                        preutter - overlap
                                    } else {
                                        preutter
                                    }
                                })
                                .unwrap_or(60.0);
                            let duration = requested.max(5.0).min((remaining * 0.5).max(5.0));
                            resolved[part_idx] = duration;
                            remaining = (remaining - duration).max(0.0);
                        }
                        resolved[0] = remaining;
                        resolved
                    };
                    let mut sub_position_ms = note.position_ms;
                    let mut prev_vowel: Option<String> = None;
                    for (part_idx, part) in parts.into_iter().enumerate() {
                        let sub_duration_ms = durations[part_idx];
                        let mut sub_envelope = note.envelope.clone();
                        // Smooth crossfade transitions between intra-note phonemes:
                        // Preserve user-authored attack on the first phone and release on the last phone,
                        // while ensuring interior junctions have seamless crossfade boundaries.
                        if part_idx > 0 {
                            sub_envelope.p1 = 0.0;
                            sub_envelope.p2 = 5.0;
                            sub_envelope.v1 = 0.0;
                            sub_envelope.v2 = 100.0;
                        }
                        if part_idx < num_parts - 1 {
                            sub_envelope.p4 = 0.0;
                            sub_envelope.p5 = 35.0;
                            sub_envelope.v4 = 100.0;
                            sub_envelope.v5 = 0.0;
                        }

                        // Resolver contra o voicebank e encadear transições VCV se existirem
                        let mut resolved_alias = None;
                        let mut coda_trunc = false;
                        let mut phone_lyric = part.to_string();

                        // 1. Tentar VCV se houver vogal anterior
                        if let Some(pv) = prev_vowel.as_deref() {
                            let vcv_cands = [
                                format!("{pv} {part}"),
                                format!("{pv}_{part}"),
                                format!("* {part}"),
                                part.to_string(),
                            ];
                            for cand in &vcv_cands {
                                for spelling in crate::phonemizer::romaji::lyric_candidates(cand) {
                                    if let Some(entry) =
                                        vb.find_mapped_entry(&spelling, &note.pitch)
                                    {
                                        resolved_alias = Some(entry.alias.clone());
                                        phone_lyric = entry.alias.clone();
                                        break;
                                    }
                                }
                                if resolved_alias.is_some() {
                                    break;
                                }
                            }
                        }

                        // 2. Tentar candidatos diretos ou romaji/kana
                        if resolved_alias.is_none() {
                            for cand in [part, &format!("- {part}")] {
                                for spelling in crate::phonemizer::romaji::lyric_candidates(cand) {
                                    if let Some(entry) =
                                        vb.find_mapped_entry(&spelling, &note.pitch)
                                    {
                                        resolved_alias = Some(entry.alias.clone());
                                        phone_lyric = entry.alias.clone();
                                        break;
                                    }
                                }
                                if resolved_alias.is_some() {
                                    break;
                                }
                            }
                        }

                        // 3. Fallback inteligente de coda com corte de vogal posterior (coda truncation)
                        if resolved_alias.is_none() {
                            let pv = prev_vowel.as_deref().unwrap_or("");
                            if let Some((entry, is_trunc)) =
                                Self::find_coda_fallback_entry(vb, pv, part, &note.pitch)
                            {
                                resolved_alias = Some(entry.alias.clone());
                                coda_trunc = is_trunc;
                                phone_lyric = if is_trunc && !pv.is_empty() {
                                    format!("{pv} {part}")
                                } else {
                                    entry.alias.clone()
                                };
                            }
                        }

                        prev_vowel = Self::extract_vowel(part).map(str::to_owned);

                        phones.push(RenderPhone {
                            note_index: i,
                            lyric: phone_lyric,
                            pitch: note.pitch.clone(),
                            position_ms: sub_position_ms,
                            duration_ms: sub_duration_ms,
                            envelope: sub_envelope,
                            expressions: note.expressions.clone(),
                            pitch_bend: note.pitch_bend.clone(),
                            vibrato: note.vibrato.clone(),
                            flags: note.flags.clone(),
                            resolved_alias,
                            resolved_timbre: note.timbre.clone(),
                            coda_truncation: coda_trunc,
                        });
                        sub_position_ms += sub_duration_ms;
                    }
                    continue;
                }
            }

            let mut resolved_alias = None;
            let mut coda_trunc = false;
            let mut phone_lyric = raw_lyric.to_string();

            // 1. Tentar VCV se houver vogal anterior
            if let Some(pv) = global_prev_vowel.as_deref() {
                let vcv_cands = [
                    format!("{pv} {raw_lyric}"),
                    format!("{pv}_{raw_lyric}"),
                    format!("* {raw_lyric}"),
                ];
                for cand in &vcv_cands {
                    for spelling in crate::phonemizer::romaji::lyric_candidates(cand) {
                        if let Some(entry) = vb.find_mapped_entry(&spelling, &note.pitch) {
                            resolved_alias = Some(entry.alias.clone());
                            phone_lyric = entry.alias.clone();
                            break;
                        }
                    }
                    if resolved_alias.is_some() {
                        break;
                    }
                }
            }

            // 2. Tentar candidatos diretos ou romaji/kana (ex: "- こ" ou "こ" para "ko")
            if resolved_alias.is_none() {
                for cand in [raw_lyric, &format!("- {raw_lyric}")] {
                    for spelling in crate::phonemizer::romaji::lyric_candidates(cand) {
                        if let Some(entry) = vb.find_mapped_entry(&spelling, &note.pitch) {
                            resolved_alias = Some(entry.alias.clone());
                            phone_lyric = entry.alias.clone();
                            break;
                        }
                    }
                    if resolved_alias.is_some() {
                        break;
                    }
                }
            }

            // 3. Fallback inteligente de Coda com corte de vogal posterior
            if resolved_alias.is_none() {
                let pv = global_prev_vowel.as_deref().unwrap_or("");
                if let Some((entry, is_trunc)) =
                    Self::find_coda_fallback_entry(vb, pv, raw_lyric, &note.pitch)
                {
                    resolved_alias = Some(entry.alias.clone());
                    coda_trunc = is_trunc;
                    phone_lyric = if is_trunc && !pv.is_empty() {
                        format!("{pv} {raw_lyric}")
                    } else {
                        entry.alias.clone()
                    };
                }
            }

            global_prev_vowel = Self::extract_vowel(raw_lyric).map(str::to_owned);

            phones.push(RenderPhone {
                note_index: i,
                lyric: phone_lyric,
                pitch: note.pitch.clone(),
                position_ms: note.position_ms,
                duration_ms: note.duration_ms,
                envelope: note.envelope.clone(),
                expressions: note.expressions.clone(),
                pitch_bend: note.pitch_bend.clone(),
                vibrato: note.vibrato.clone(),
                flags: note.flags.clone(),
                resolved_alias,
                resolved_timbre: note.timbre.clone(),
                coda_truncation: coda_trunc,
            });
        }
        phones
    }

    fn apply_japanese(notes: &[UNote], vb: &Voicebank, mode: PhonemizerMode) -> Vec<RenderPhone> {
        CoreJapanesePhonemizer::apply_japanese(notes, vb, mode)
    }

    pub fn find_coda_fallback_entry<'a>(
        vb: &'a Voicebank,
        prev_vowel: &str,
        consonant: &str,
        pitch_name: &str,
    ) -> Option<(&'a crate::oto::OtoEntry, bool)> {
        let cons = consonant.trim();
        let pv = prev_vowel.trim();
        if cons.is_empty() {
            return None;
        }
        let pv_kana = crate::phonemizer::romaji::romaji_to_hiragana(pv);

        // 1. Candidatos diretos de coda
        let direct_candidates = if !pv.is_empty() {
            vec![
                format!("{pv} {cons}"),
                format!("{pv}_{cons}"),
                format!("{pv}-{cons}"),
                format!("{pv} {cons}・"),
                format!("{pv_kana} {cons}"),
                format!("{pv_kana}_{cons}"),
                format!("{pv_kana}-{cons}"),
                format!("_{cons}"),
                cons.to_string(),
            ]
        } else {
            vec![cons.to_string(), format!("- {cons}")]
        };

        for cand in &direct_candidates {
            if let Some(entry) = vb.find_mapped_entry(cand, pitch_name) {
                return Some((entry, false));
            }
        }

        // 2. Fallback de Coda Truncation para voicebanks sem alias VC puro
        let syllables: &[&str] = match cons {
            "s" => &["sa", "se", "su", "so", "si", "さ", "せ", "す", "そ", "し"],
            "k" => &["ka", "ke", "ku", "ko", "ki", "か", "け", "く", "こ", "き"],
            "t" => &["ta", "te", "to", "tsu", "chi", "た", "て", "と", "つ", "ち"],
            "p" => &[
                "pa", "pe", "pu", "po", "pi", "ぱ", "ぺ", "ぷ", "ぽ", "pi", "ぴ",
            ],
            "f" | "h" => &[
                "ha", "he", "fu", "ho", "hi", "fa", "fe", "fo", "fi", "は", "へ", "ふ", "ほ", "ひ",
            ],
            "m" => &[
                "ma", "me", "mu", "mo", "mi", "ま", "me", "mu", "mo", "mi", "ま", "め", "む", "も",
                "み",
            ],
            "n" => &[
                "na", "ne", "nu", "no", "ni", "n", "ん", "な", "ね", "ぬ", "の", "に",
            ],
            "r" | "l" => &[
                "ra", "re", "ru", "ro", "ri", "la", "le", "lu", "lo", "li", "ら", "れ", "る", "ろ",
                "り",
            ],
            "z" | "j" => &["za", "ze", "zu", "zo", "ji", "ざ", "ぜ", "ず", "ぞ", "じ"],
            "b" => &["ba", "be", "bu", "bo", "bi", "ば", "べ", "ぶ", "ぼ", "び"],
            "d" => &["da", "de", "do", "だ", "で", "ど"],
            "g" => &["ga", "ge", "gu", "go", "gi", "が", "げ", "ぐ", "ご", "ぎ"],
            "sh" => &[
                "sha", "she", "shu", "sho", "shi", "しゃ", "しぇ", "しゅ", "しょ", "し",
            ],
            "ch" => &[
                "cha", "che", "chu", "cho", "chi", "ちゃ", "ちぇ", "ちゅ", "ちょ", "ち",
            ],
            "ts" => &["tsa", "tse", "tsu", "tso", "tsi", "つ"],
            _ => &[],
        };

        if !pv.is_empty() {
            for syl in syllables {
                let vcv_cands = [
                    format!("{pv} {syl}"),
                    format!("{pv}_{syl}"),
                    format!("{pv}-{syl}"),
                    format!("{pv_kana} {syl}"),
                    format!("{pv_kana}_{syl}"),
                    format!("{pv_kana}-{syl}"),
                ];
                for cand in &vcv_cands {
                    if let Some(entry) = vb.find_mapped_entry(cand, pitch_name) {
                        return Some((entry, true));
                    }
                }
            }
        }

        for syl in syllables {
            if let Some(entry) = vb.find_mapped_entry(syl, pitch_name) {
                return Some((entry, true));
            }
        }

        None
    }

    /// Port of OpenUtau's legacy `JapaneseVCVPhonemizer.Process` candidate
    /// order.  This intentionally does not use the larger Kamafeu presamp
    /// resolver: presamp is a different OpenUtau phonemizer and must not
    /// silently change the legacy VCV contract.
    fn apply_openutau_vcv(notes: &[UNote], vb: &Voicebank) -> Vec<RenderPhone> {
        let mut phones: Vec<RenderPhone> = Vec::new();
        let mut previous_vowel: Option<String> = None;
        let mut previous_end_ms: Option<f64> = None;

        for (note_index, note) in notes.iter().enumerate() {
            let lyric = note
                .phonetic_hint
                .as_deref()
                .unwrap_or(note.lyric.as_str())
                .trim();
            if lyric.is_empty() || lyric == "R" {
                previous_vowel = None;
                previous_end_ms = None;
                continue;
            }
            if lyric.starts_with('+') {
                if let Some(last) = phones.last_mut() {
                    last.duration_ms += note.duration_ms;
                }
                previous_end_ms = Some(note.position_ms + note.duration_ms);
                continue;
            }

            let phrase_start = previous_end_ms
                .map(|end| note.position_ms > end + 0.001)
                .unwrap_or(true);
            let mut candidates = vec![format!("- {lyric}"), lyric.to_string()];
            if !phrase_start {
                if let Some(vowel) = previous_vowel.as_deref() {
                    candidates = vec![
                        format!("{vowel} {lyric}"),
                        format!("{vowel}_{lyric}"),
                        format!("* {lyric}"),
                        lyric.to_string(),
                        format!("- {lyric}"),
                    ];
                }
            }

            let mut coda_trunc = false;
            let mut entry = candidates.iter().find_map(|candidate| {
                for spelling in crate::phonemizer::romaji::lyric_candidates(candidate) {
                    if let Some(entry) = vb.find_mapped_entry(&spelling, &note.pitch) {
                        return Some(entry);
                    }
                }
                None
            });

            if entry.is_none() {
                if let Some(pv) = previous_vowel.as_deref() {
                    if let Some((fallback, is_trunc)) =
                        Self::find_coda_fallback_entry(vb, pv, lyric, &note.pitch)
                    {
                        entry = Some(fallback);
                        coda_trunc = is_trunc;
                    }
                } else if let Some((fallback, is_trunc)) =
                    Self::find_coda_fallback_entry(vb, "", lyric, &note.pitch)
                {
                    entry = Some(fallback);
                    coda_trunc = is_trunc;
                }
            }

            let alias = entry
                .map(|entry| entry.alias.clone())
                .unwrap_or_else(|| lyric.to_string());
            let current_vowel = Self::extract_vowel(lyric).map(str::to_owned);
            phones.push(RenderPhone {
                note_index,
                lyric: if coda_trunc && previous_vowel.is_some() {
                    format!("{} {}", previous_vowel.as_deref().unwrap(), lyric)
                } else {
                    alias.clone()
                },
                pitch: note.pitch.clone(),
                position_ms: note.position_ms,
                duration_ms: note.duration_ms,
                envelope: note.envelope.clone(),
                expressions: note.expressions.clone(),
                pitch_bend: note.pitch_bend.clone(),
                vibrato: note.vibrato.clone(),
                flags: note.flags.clone(),
                resolved_alias: entry.map(|entry| entry.alias.clone()),
                resolved_timbre: note.timbre.clone(),
                coda_truncation: coda_trunc,
            });
            previous_vowel = current_vowel;
            previous_end_ms = Some(note.position_ms + note.duration_ms);
        }
        phones
    }

    /// OpenUtau's basic Japanese CV-VV lookup: explicit phonetic hints are
    /// authoritative; consonant notes use CV aliases, while two adjacent
    /// vowel notes may use a VV alias.  This is deliberately not VCV: a
    /// consonant note must never inherit the preceding vowel here.
    fn apply_openutau_cv(notes: &[UNote], vb: &Voicebank) -> Vec<RenderPhone> {
        let mut phones: Vec<RenderPhone> = Vec::new();
        let mut previous_vowel: Option<String> = None;
        let mut previous_end_ms: Option<f64> = None;
        for (note_index, note) in notes.iter().enumerate() {
            let lyric = note
                .phonetic_hint
                .as_deref()
                .unwrap_or(note.lyric.as_str())
                .trim();
            if lyric.is_empty() || lyric == "R" {
                previous_vowel = None;
                previous_end_ms = None;
                continue;
            }
            if lyric.starts_with('+') {
                if let Some(last) = phones.last_mut() {
                    last.duration_ms += note.duration_ms;
                }
                previous_end_ms = Some(note.position_ms + note.duration_ms);
                continue;
            }

            let phrase_start = previous_end_ms
                .map(|end| note.position_ms > end + 0.001)
                .unwrap_or(true);
            // `extract_vowel("か")` is `a`, but `か` is still a CV syllable.
            // VV is valid only for an isolated vowel lyric, never for a CV
            // note whose vowel is merely its nucleus.
            let current_vowel = Self::extract_vowel(lyric)
                .filter(|_| Self::extract_consonant(lyric).is_none())
                .map(str::to_owned);
            let candidates = if note.phonetic_hint.is_some() {
                vec![lyric.to_string()]
            } else if !phrase_start {
                if let (Some(previous_vowel), Some(_current_vowel)) =
                    (previous_vowel.as_deref(), current_vowel.as_deref())
                {
                    // Japanese CV-VV banks conventionally spell the vowel
                    // handoff as `previous_vowel current_vowel`.  Keep the
                    // plain CV fallback for banks without that recording.
                    vec![
                        format!("{previous_vowel} {lyric}"),
                        format!("{previous_vowel}_{lyric}"),
                        lyric.to_string(),
                    ]
                } else {
                    vec![format!("- {lyric}"), lyric.to_string()]
                }
            } else {
                vec![format!("- {lyric}"), lyric.to_string()]
            };
            let entry = candidates
                .iter()
                .find_map(|candidate| vb.find_mapped_entry(candidate, &note.pitch));
            let alias = entry
                .map(|entry| entry.alias.clone())
                .unwrap_or_else(|| lyric.to_string());
            phones.push(RenderPhone {
                note_index,
                lyric: alias.clone(),
                pitch: note.pitch.clone(),
                position_ms: note.position_ms,
                duration_ms: note.duration_ms,
                envelope: note.envelope.clone(),
                expressions: note.expressions.clone(),
                pitch_bend: note.pitch_bend.clone(),
                vibrato: note.vibrato.clone(),
                flags: note.flags.clone(),
                resolved_alias: entry.map(|entry| entry.alias.clone()),
                resolved_timbre: note.timbre.clone(),
                coda_truncation: false,
            });
            previous_vowel = current_vowel;
            previous_end_ms = Some(note.position_ms + note.duration_ms);
        }
        phones
    }

    /// Port of the legacy OpenUtau Japanese CVVC contract. The main CV is
    /// kept on the current note and the optional V-C fragment is placed at
    /// the end of that same note, using the next note's oto timing.
    fn apply_openutau_cvvc(notes: &[UNote], vb: &Voicebank) -> Vec<RenderPhone> {
        fn make_phone(
            note_index: usize,
            note: &UNote,
            alias: String,
            position_ms: f64,
            duration_ms: f64,
        ) -> RenderPhone {
            RenderPhone {
                note_index,
                lyric: alias.clone(),
                pitch: note.pitch.clone(),
                position_ms,
                duration_ms,
                envelope: note.envelope.clone(),
                expressions: note.expressions.clone(),
                pitch_bend: note.pitch_bend.clone(),
                vibrato: note.vibrato.clone(),
                flags: note.flags.clone(),
                resolved_alias: Some(alias),
                resolved_timbre: note.timbre.clone(),
                coda_truncation: false,
            }
        }

        let mut phones: Vec<RenderPhone> = Vec::new();
        let mut previous_end_ms: Option<f64> = None;

        for (note_index, note) in notes.iter().enumerate() {
            let lyric = note
                .phonetic_hint
                .as_deref()
                .unwrap_or(note.lyric.as_str())
                .trim();
            if lyric.is_empty() || lyric == "R" {
                previous_end_ms = None;
                continue;
            }
            if lyric.starts_with('+') {
                if let Some(last) = phones.last_mut() {
                    last.duration_ms += note.duration_ms;
                }
                previous_end_ms = Some(note.position_ms + note.duration_ms);
                continue;
            }

            let phrase_start = previous_end_ms
                .map(|end| note.position_ms > end + 0.001)
                .unwrap_or(true);
            let mut candidates = if note.phonetic_hint.is_some() {
                vec![lyric.to_string()]
            } else if phrase_start {
                vec![format!("- {lyric}"), lyric.to_string()]
            } else {
                // CVVC has a separate outgoing VC phone.  The main phone is
                // therefore always the current CV, never a VCV alias that
                // would repeat the same consonant transition.
                vec![format!("* {lyric}"), lyric.to_string()]
            };
            let main_entry = candidates
                .drain(..)
                .find_map(|candidate| vb.find_mapped_entry(&candidate, &note.pitch));
            let main_alias = main_entry
                .map(|entry| entry.alias.clone())
                .unwrap_or_else(|| lyric.to_string());

            let next = notes.get(note_index + 1).filter(|next| {
                let next_lyric = next
                    .phonetic_hint
                    .as_deref()
                    .unwrap_or(next.lyric.as_str())
                    .trim();
                !next_lyric.is_empty()
                    && next_lyric != "R"
                    && !next_lyric.starts_with('+')
                    && (next.position_ms - (note.position_ms + note.duration_ms)).abs() <= 0.001
            });

            let mut vc: Option<(String, f64)> = None;
            if let Some(next) = next {
                let next_lyric = next
                    .phonetic_hint
                    .as_deref()
                    .unwrap_or(next.lyric.as_str())
                    .trim();
                // A CV lyric such as `さ` has vowel nucleus `a`, but it is
                // still a consonant onset and therefore needs the outgoing
                // VC fragment from the preceding note.
                let next_is_plain_vowel = Self::extract_consonant(next_lyric).is_none();
                if !next_is_plain_vowel {
                    let vowel = Self::extract_vowel(lyric).unwrap_or("");
                    let consonant = Self::extract_consonant(next_lyric).unwrap_or("");
                    if !vowel.is_empty() && !consonant.is_empty() {
                        let substitute = match consonant {
                            "ch" | "ty" | "ts" => Some("t"),
                            "j" | "dy" => Some("d"),
                            "gy" => Some("g"),
                            "ky" => Some("k"),
                            "py" => Some("p"),
                            "ny" => Some("n"),
                            "ry" => Some("r"),
                            "my" => Some("m"),
                            "hy" | "f" => Some("h"),
                            "by" | "v" => Some("b"),
                            "dz" => Some("z"),
                            "l" => Some("r"),
                            "ly" => Some("l"),
                            _ => None,
                        };
                        let mut vc_candidates = vec![format!("{vowel} {consonant}")];
                        if let Some(substitute) = substitute {
                            vc_candidates.push(format!("{vowel} {substitute}"));
                        }
                        if let Some(entry) = vc_candidates
                            .iter()
                            .find_map(|candidate| vb.find_mapped_entry(candidate, &note.pitch))
                        {
                            let next_entry = vb.find_mapped_entry(next_lyric, &next.pitch);
                            let authored_ms = next_entry
                                .map(|entry| {
                                    if entry.overlap < 0.0 {
                                        entry.preutterance - entry.overlap
                                    } else {
                                        entry.preutterance
                                    }
                                })
                                .unwrap_or(120.0);
                            let scaled = authored_ms
                                * consonant_velocity_time_scale(
                                    next.expressions.consonant_velocity,
                                );
                            let vc_len = scaled.max(0.0).min((note.duration_ms * 0.5).max(0.0));
                            vc = Some((entry.alias.clone(), vc_len));
                        }
                    }
                }
            }

            let main_duration = vc
                .as_ref()
                .map(|(_, length)| (note.duration_ms - *length).max(0.0))
                .unwrap_or(note.duration_ms);
            phones.push(make_phone(
                note_index,
                note,
                main_alias,
                note.position_ms,
                main_duration,
            ));
            if let Some((vc_alias, vc_len)) = vc {
                phones.push(make_phone(
                    note_index,
                    note,
                    vc_alias,
                    note.position_ms + note.duration_ms - vc_len,
                    vc_len,
                ));
            }
            previous_end_ms = Some(note.position_ms + note.duration_ms);
        }
        phones
    }

    fn apply_english(notes: &[UNote], vb: &Voicebank, mode: PhonemizerMode) -> Vec<RenderPhone> {
        let mut phones: Vec<RenderPhone> = Vec::new();
        let mut prev_vowel: Option<String> = None;
        let mut prev_note_end_ms: Option<f64> = None;

        for (note_index, note) in notes.iter().enumerate() {
            if note.lyric.trim().is_empty() || note.lyric.trim() == "R" {
                prev_vowel = None;
                prev_note_end_ms = None;
                continue;
            }
            let is_phrase_start = match prev_note_end_ms {
                Some(end_ms) => note.position_ms > end_ms + 0.001,
                None => true,
            };

            if is_phrase_start {
                prev_vowel = None;
            }

            let word_phones = if let Some(hint) = note.phonetic_hint.as_deref() {
                hint.split([',', ' '])
                    .filter(|token| !token.is_empty())
                    .map(|token| {
                        if mode == PhonemizerMode::EnglishXSampa {
                            token.to_string()
                        } else {
                            token.to_lowercase()
                        }
                    })
                    .collect::<Vec<_>>()
            } else {
                match mode {
                PhonemizerMode::EnglishArpasing | PhonemizerMode::EnglishArpasingPlus => {
                    if let Some(tokens) = Self::openutau_arpasing_tokens(&note.lyric, vb) {
                        tokens
                    } else {
                        // Arpasing is an explicit-phone mode when the singer
                        // does not ship its dictionary. Do not silently turn
                        // an English word into Kamafeu-specific graphemes.
                        crate::terminal_log::debug(
                            "Phonemizer",
                            format!("mode=EnglishArpasing word={:?} fallback=passthrough reason=missing_arpasing_yaml", note.lyric),
                        );
                        EnglishPhonemizer::phonetic_tokens(&note.lyric)
                    }
                }
                PhonemizerMode::EnglishG2P => Self::openutau_dictionary_tokens(&note.lyric, mode)
                    .unwrap_or_else(|| {
                        crate::terminal_log::debug(
                            "Phonemizer",
                            format!("mode=EnglishG2P word={:?} fallback=passthrough reason=missing_dictionary_entry", note.lyric),
                        );
                        EnglishPhonemizer::phonetic_tokens(&note.lyric)
                    }),
                _ => EnglishPhonemizer::phonetic_tokens(&note.lyric),
                }
            };
            if word_phones.is_empty() {
                continue;
            }

            let sub_dur = note.duration_ms / word_phones.len() as f64;
            for (idx, p) in word_phones.iter().enumerate() {
                let sub_pos = note.position_ms + (idx as f64 * sub_dur);
                let mut alias = p.clone();

                if is_phrase_start && idx == 0 {
                    let head_try = format!("- {}", p);
                    if let Some(entry) = vb.find_mapped_entry(&head_try, &note.pitch) {
                        alias = entry.alias.clone();
                    }
                } else if idx == 0 && !is_phrase_start {
                    if let Some(ref pv) = prev_vowel {
                        let vc_try = format!("{} {}", pv, p);
                        if let Some(entry) = vb.find_mapped_entry(&vc_try, &note.pitch) {
                            let stretch =
                                consonant_velocity_time_scale(note.expressions.consonant_velocity);
                            let authored = if entry.overlap < 0.0 {
                                entry.preutterance - entry.overlap
                            } else {
                                entry.preutterance
                            } * stretch;
                            let vc_dur = authored.max(5.0).min((note.duration_ms * 0.5).max(5.0));
                            if let Some(last) = phones.last_mut() {
                                let borrow = vc_dur.min((last.duration_ms - 20.0).max(0.0));
                                if borrow > 0.0 {
                                    last.duration_ms -= borrow;
                                    phones.push(RenderPhone {
                                        note_index,
                                        lyric: entry.alias.clone(),
                                        pitch: note.pitch.clone(),
                                        position_ms: sub_pos - borrow,
                                        duration_ms: borrow,
                                        envelope: crate::dsp::envelope::UtauEnvelope::default(),
                                        expressions: note.expressions.clone(),
                                        pitch_bend: crate::project::model::UPitchBend::default(),
                                        vibrato: crate::dsp::pitch::VibratoParam::default(),
                                        flags: note.flags.clone(),
                                        resolved_alias: None,
                                        resolved_timbre: None,
                                        coda_truncation: false,
                                    });
                                }
                            }
                        }
                    }
                } else if let Some(ref pv) = prev_vowel {
                    let vc_try = format!("{} {}", pv, p);
                    if let Some(entry) = vb.find_mapped_entry(&vc_try, &note.pitch) {
                        alias = entry.alias.clone();
                    }
                }

                if EnglishPhonemizer::is_vowel(p)
                    || (mode == PhonemizerMode::EnglishXSampa
                        && matches!(
                            p.as_str(),
                            "a" | "A"
                                | "@"
                                | "{"
                                | "V"
                                | "O"
                                | "E"
                                | "3"
                                | "eI"
                                | "I"
                                | "i"
                                | "oU"
                                | "OI"
                                | "U"
                                | "u"
                                | "Q"
                                | "Ol"
                                | "Q@"
                                | "2"
                                | "6"
                                | "7"
                                | "8"
                                | "9"
                                | "&"
                                | "}"
                                | "1"
                                | "e"
                                | "o"
                                | "i:"
                                | "u:"
                                | "O:"
                        ))
                {
                    prev_vowel = Some(p.clone());
                } else {
                    prev_vowel = None;
                }

                let resolved_entry = if matches!(
                    mode,
                    PhonemizerMode::EnglishArpasing | PhonemizerMode::EnglishArpasingPlus
                ) {
                    std::iter::once(alias.as_str())
                        .chain(Self::arpasing_vowel_fallbacks(p).iter().copied())
                        .find_map(|candidate| vb.find_mapped_entry(candidate, &note.pitch))
                } else {
                    vb.find_mapped_entry(&alias, &note.pitch)
                };
                if let Some(entry) = resolved_entry {
                    alias = entry.alias.clone();
                }

                phones.push(RenderPhone {
                    note_index,
                    lyric: alias,
                    pitch: note.pitch.clone(),
                    position_ms: sub_pos,
                    duration_ms: sub_dur,
                    envelope: note.envelope.clone(),
                    expressions: note.expressions.clone(),
                    pitch_bend: note.pitch_bend.clone(),
                    vibrato: note.vibrato.clone(),
                    flags: note.flags.clone(),
                    resolved_alias: None,
                    resolved_timbre: None,
                    coda_truncation: false,
                });
            }

            prev_note_end_ms = Some(note.position_ms + note.duration_ms);
        }

        phones
    }

    /// OpenUtau's `ArpasingPhonemizer` is a Latin diphone phonemizer: aliases
    /// are selected from the previous symbol and the current symbol, with a
    /// leading `-` at a phrase boundary.  The old Kamafeu path tracked only
    /// the previous vowel, which lost clusters such as `s t ae`.  Keep this
    /// implementation separate from the generic G2P path so its alias graph
    /// can be compared directly with OpenUtau's `LatinDiphonePhonemizer`.
    fn apply_arpasing(notes: &[UNote], vb: &Voicebank) -> Vec<RenderPhone> {
        let mut phones = Vec::new();
        let mut previous_symbol: Option<String> = None;

        for (note_index, note) in notes.iter().enumerate() {
            let lyric = note.lyric.trim();
            if lyric.is_empty() || lyric.eq_ignore_ascii_case("r") {
                previous_symbol = None;
                continue;
            }

            let phrase_start = note_index == 0
                || notes
                    .get(note_index.saturating_sub(1))
                    .is_none_or(|previous| {
                        previous.position_ms + previous.duration_ms < note.position_ms - 0.001
                    });
            if phrase_start {
                previous_symbol = None;
            }

            let symbols = if let Some(hint) = note.phonetic_hint.as_deref() {
                hint.split_whitespace()
                    .filter(|symbol| !symbol.is_empty())
                    .map(str::to_lowercase)
                    .collect::<Vec<_>>()
            } else {
                Self::openutau_arpasing_tokens(lyric, vb).unwrap_or_else(|| {
                    crate::terminal_log::debug(
                        "Phonemizer",
                        format!("mode=EnglishArpasing word={lyric:?} fallback=passthrough reason=missing_arpasing_yaml"),
                    );
                    EnglishPhonemizer::phonetic_tokens(lyric)
                })
            };
            if symbols.is_empty() {
                continue;
            }

            let phrase_end = notes.get(note_index + 1).is_none_or(|next| {
                next.lyric.trim().is_empty()
                    || next.lyric.eq_ignore_ascii_case("r")
                    || next.position_ms > note.position_ms + note.duration_ms + 0.001
            });
            let symbol_count = (symbols.len() + usize::from(phrase_end)) as f64;
            let duration = note.duration_ms / symbol_count;
            for (symbol_index, symbol) in symbols.iter().enumerate() {
                let previous = if symbol_index == 0 {
                    previous_symbol.as_deref().unwrap_or("-")
                } else {
                    symbols[symbol_index - 1].as_str()
                };
                let alias = Self::resolve_arpasing_alias(previous, symbol, vb, note);
                phones.push(RenderPhone {
                    note_index,
                    lyric: alias,
                    pitch: note.pitch.clone(),
                    position_ms: note.position_ms + symbol_index as f64 * duration,
                    duration_ms: duration,
                    envelope: note.envelope.clone(),
                    expressions: note.expressions.clone(),
                    pitch_bend: note.pitch_bend.clone(),
                    vibrato: note.vibrato.clone(),
                    flags: note.flags.clone(),
                    resolved_alias: None,
                    resolved_timbre: note.timbre.clone(),
                    coda_truncation: false,
                });
            }

            if phrase_end {
                let previous = symbols.last().map(String::as_str).unwrap_or("-");
                let alias = Self::resolve_arpasing_alias(previous, "-", vb, note);
                phones.push(RenderPhone {
                    note_index,
                    lyric: alias,
                    pitch: note.pitch.clone(),
                    position_ms: note.position_ms + symbols.len() as f64 * duration,
                    duration_ms: duration,
                    envelope: note.envelope.clone(),
                    expressions: note.expressions.clone(),
                    pitch_bend: note.pitch_bend.clone(),
                    vibrato: note.vibrato.clone(),
                    flags: note.flags.clone(),
                    resolved_alias: None,
                    resolved_timbre: note.timbre.clone(),
                    coda_truncation: false,
                });
            }

            previous_symbol = symbols.last().cloned();
        }
        phones
    }

    fn resolve_arpasing_alias(
        previous: &str,
        symbol: &str,
        vb: &Voicebank,
        note: &UNote,
    ) -> String {
        let candidate = format!("{previous} {symbol}");
        if let Some(entry) = vb.find_mapped_entry(&candidate, &note.pitch) {
            return entry.alias.clone();
        }
        for fallback in Self::arpasing_vowel_fallbacks(symbol) {
            let candidate = format!("{previous} {fallback}");
            if let Some(entry) = vb.find_mapped_entry(&candidate, &note.pitch) {
                return entry.alias.clone();
            }
        }
        if let Some(entry) = vb.find_mapped_entry(&format!("- {symbol}"), &note.pitch) {
            return entry.alias.clone();
        }
        format!("{previous} {symbol}")
    }

    fn apply_portuguese(notes: &[UNote], vb: &Voicebank, mode: PhonemizerMode) -> Vec<RenderPhone> {
        let mut phones: Vec<RenderPhone> = Vec::new();
        let mut prev_vowel: Option<String> = None;
        let mut prev_note_end_ms: Option<f64> = None;

        for (note_index, note) in notes.iter().enumerate() {
            if note.lyric.trim().is_empty() || note.lyric.trim() == "R" {
                prev_vowel = None;
                prev_note_end_ms = None;
                continue;
            }
            let is_phrase_start = match prev_note_end_ms {
                Some(end_ms) => note.position_ms > end_ms + 0.001,
                None => true,
            };

            if is_phrase_start {
                prev_vowel = None;
            }

            let syllables = match mode {
                PhonemizerMode::PortugueseG2P => {
                    PortuguesePhonemizer::word_to_phonemes(&note.lyric)
                }
                _ => PortuguesePhonemizer::phonetic_tokens(&note.lyric),
            };
            if syllables.is_empty() {
                continue;
            }

            let sub_dur = note.duration_ms / syllables.len() as f64;
            for (idx, syl) in syllables.iter().enumerate() {
                let sub_pos = note.position_ms + (idx as f64 * sub_dur);
                let mut alias = syl.clone();

                if is_phrase_start && idx == 0 {
                    let head_try = format!("- {}", syl);
                    if let Some(entry) = vb.find_mapped_entry(&head_try, &note.pitch) {
                        alias = entry.alias.clone();
                    }
                } else if mode == PhonemizerMode::PortugueseVCV {
                    if let Some(ref pv) = prev_vowel {
                        let vcv_try = format!("{} {}", pv, syl);
                        if let Some(entry) = vb.find_mapped_entry(&vcv_try, &note.pitch) {
                            alias = entry.alias.clone();
                        }
                    }
                } else if mode == PhonemizerMode::PortugueseCVVC {
                    if let (Some(ref pv), Some(cc)) = (
                        prev_vowel.as_ref(),
                        PortuguesePhonemizer::extract_consonant(syl),
                    ) {
                        let vc_try = format!("{} {}", pv, cc);
                        if let Some(entry) = vb.find_mapped_entry(&vc_try, &note.pitch) {
                            let stretch =
                                consonant_velocity_time_scale(note.expressions.consonant_velocity);
                            let authored = if entry.overlap < 0.0 {
                                entry.preutterance - entry.overlap
                            } else {
                                entry.preutterance
                            } * stretch;
                            let vc_dur = authored.max(5.0).min((sub_dur * 0.5).max(5.0));
                            if let Some(last) = phones.last_mut() {
                                let borrow = vc_dur.min((last.duration_ms - 20.0).max(0.0));
                                if borrow > 0.0 {
                                    last.duration_ms -= borrow;
                                    phones.push(RenderPhone {
                                        note_index,
                                        lyric: entry.alias.clone(),
                                        pitch: note.pitch.clone(),
                                        position_ms: sub_pos - borrow,
                                        duration_ms: borrow,
                                        envelope: crate::dsp::envelope::UtauEnvelope::default(),
                                        expressions: note.expressions.clone(),
                                        pitch_bend: crate::project::model::UPitchBend::default(),
                                        vibrato: crate::dsp::pitch::VibratoParam::default(),
                                        flags: note.flags.clone(),
                                        resolved_alias: None,
                                        resolved_timbre: None,
                                        coda_truncation: false,
                                    });
                                }
                            }
                        }
                    }
                }

                if let Some(v) = PortuguesePhonemizer::extract_vowel(syl) {
                    prev_vowel = Some(v.to_string());
                }

                if let Some(entry) = vb.find_mapped_entry(&alias, &note.pitch) {
                    alias = entry.alias.clone();
                }

                phones.push(RenderPhone {
                    note_index,
                    lyric: alias,
                    pitch: note.pitch.clone(),
                    position_ms: sub_pos,
                    duration_ms: sub_dur,
                    envelope: note.envelope.clone(),
                    expressions: note.expressions.clone(),
                    pitch_bend: note.pitch_bend.clone(),
                    vibrato: note.vibrato.clone(),
                    flags: note.flags.clone(),
                    resolved_alias: None,
                    resolved_timbre: None,
                    coda_truncation: false,
                });
            }

            prev_note_end_ms = Some(note.position_ms + note.duration_ms);
        }

        phones
    }
}

#[cfg(test)]
mod tests;
