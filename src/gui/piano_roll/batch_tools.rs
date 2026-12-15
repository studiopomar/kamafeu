//! Selection-scoped transformations. Preview data never mutates the project.
use super::{MusicalScale, PianoRollState};
use crate::config::AppLanguage;
use crate::gui::theme::ThemeConfig;
use crate::project::model::{UNote, UPitchBend};
use eframe::egui::{self, Pos2, Rect, Rounding, Stroke};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Repeat,
    Stretch,
    Arpeggiate,
    Strum,
    Scale,
    CopyPitch,
    CopyVibrato,
    DynamicsRamp,
    Distribute,
    AlignStarts,
    SamePitch,
    InvertSelection,
}

impl Action {
    const ALL: [Self; 12] = [
        Self::Repeat,
        Self::Stretch,
        Self::Arpeggiate,
        Self::Strum,
        Self::Scale,
        Self::CopyPitch,
        Self::CopyVibrato,
        Self::DynamicsRamp,
        Self::Distribute,
        Self::AlignStarts,
        Self::SamePitch,
        Self::InvertSelection,
    ];

    fn label(self, lang: AppLanguage) -> &'static str {
        match self {
            Self::Repeat => lang.tr("Repetir", "Repeat"),
            Self::Stretch => lang.tr("Esticar", "Stretch"),
            Self::Arpeggiate => lang.tr("Arpejar", "Arpeggiate"),
            Self::Strum => "Strum",
            Self::Scale => lang.tr("Ajustar à escala", "Fit to scale"),
            Self::CopyPitch => lang.tr("Copiar pitch", "Copy pitch"),
            Self::CopyVibrato => lang.tr("Copiar vibrato", "Copy vibrato"),
            Self::DynamicsRamp => lang.tr("Rampa DYN", "DYN ramp"),
            Self::Distribute => lang.tr("Distribuir", "Distribute"),
            Self::AlignStarts => lang.tr("Alinhar inícios", "Align starts"),
            Self::SamePitch => lang.tr("Mesma altura", "Same pitch"),
            Self::InvertSelection => lang.tr("Inverter seleção", "Invert selection"),
        }
    }

    fn tooltip(self, lang: AppLanguage) -> &'static str {
        match self {
            Self::Repeat => lang.tr("Repetir a frase após seu fim, preservando letras e parâmetros.", "Repeat the phrase after its end, preserving lyrics and parameters."),
            Self::Stretch => lang.tr("Alterar o tempo da seleção e suas curvas relativas, ancorando o primeiro início.", "Scale selection timing and relative curves, anchored at its first onset."),
            Self::Arpeggiate => lang.tr("Escalonar por altura notas com o mesmo início, no passo escolhido.", "Stagger simultaneous notes by pitch using the chosen step."),
            Self::Strum => lang.tr("Escalonar acordes com um pequeno atraso entre notas.", "Stagger chords with a small delay between notes."),
            Self::Scale => lang.tr("Levar cada nota à altura mais próxima da escala ativa. Empates descem.", "Move notes to the nearest pitch in the active scale. Ties move down."),
            Self::CopyPitch => lang.tr("Copiar somente o pitchbend da nota em foco para as outras selecionadas, ajustando o tempo à duração de destino.", "Copy only the focused note's pitchbend to the other selected notes, scaling time to the target duration."),
            Self::CopyVibrato => lang.tr("Copiar somente os parâmetros de vibrato da nota em foco.", "Copy only the focused note's vibrato parameters."),
            Self::DynamicsRamp => lang.tr("Distribuir a dinâmica entre dois níveis, preservando o desenho relativo das curvas e overrides.", "Distribute dynamics between two levels, preserving relative curves and overrides."),
            Self::Distribute => lang.tr("Espaçar inícios uniformemente, mantendo o primeiro, o último e as durações.", "Space onsets evenly, preserving first and last onsets and note durations."),
            Self::AlignStarts => lang.tr("Mover os inícios das notas selecionadas para o início da nota em foco.", "Move selected note starts to the focused note's onset."),
            Self::SamePitch => lang.tr("Selecionar todas as notas da parte ativa com a altura da nota em foco.", "Select all notes in the active part matching the focused note's pitch."),
            Self::InvertSelection => lang.tr("Selecionar o complemento da seleção na parte ativa.", "Select the complement of the selection in the active part."),
        }
    }

    fn is_selection(self) -> bool {
        matches!(self, Self::SamePitch | Self::InvertSelection)
    }
}

#[derive(Debug, Clone)]
struct Context {
    selected: Vec<usize>,
    focus: Option<usize>,
    part: Option<usize>,
    scale: MusicalScale,
    root: u8,
    min_midi: u8,
    max_midi: u8,
}

impl Context {
    fn capture(notes: &[UNote], state: &PianoRollState) -> Self {
        let mut selected: Vec<_> = state
            .selected_note_indices
            .iter()
            .copied()
            .filter(|&index| index < notes.len())
            .collect();
        selected.sort_by(|&a, &b| {
            notes[a]
                .position_ms
                .total_cmp(&notes[b].position_ms)
                .then(a.cmp(&b))
        });
        Self {
            focus: state
                .selected_note_index
                .filter(|index| selected.contains(index)),
            selected,
            part: state.active_part_index,
            scale: state.active_scale,
            root: state.scale_root_key,
            min_midi: state.min_midi,
            max_midi: state.max_midi,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Parameters {
    copies: usize,
    percent: f64,
    step_ms: f64,
    strum_ms: f64,
    descending: bool,
    start_db: f64,
    end_db: f64,
}

impl Default for Parameters {
    fn default() -> Self {
        Self {
            copies: 1,
            percent: 100.0,
            step_ms: 125.0,
            strum_ms: 25.0,
            descending: false,
            start_db: 0.0,
            end_db: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
struct Session {
    action: Action,
    source: Vec<UNote>,
    context: Context,
    parameters: Parameters,
}

#[derive(Debug, Clone)]
pub(crate) struct Preview {
    pub(crate) source: Vec<UNote>,
    pub(crate) result: Vec<UNote>,
    pub(crate) selected_after: Vec<usize>,
    focus_after: Option<usize>,
    pub(crate) affected: Vec<usize>,
    pub(crate) part: Option<usize>,
    pub(crate) collisions: usize,
    pub(crate) action: Action,
}

#[derive(Debug, Default)]
pub(crate) struct BatchToolState {
    session: Option<Session>,
    preview_parameters: Option<Parameters>,
    pub(crate) preview: Option<Preview>,
    pub(crate) pending: Option<Preview>,
    allow_overlap: bool,
    message: String,
}

fn chord_groups(notes: &[UNote], selected: &[usize]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for &index in selected {
        if let Some(group) = groups
            .last_mut()
            .filter(|group| (notes[index].position_ms - notes[group[0]].position_ms).abs() <= 1.0)
        {
            group.push(index);
        } else {
            groups.push(vec![index]);
        }
    }
    groups
}

fn enabled(action: Action, notes: &[UNote], context: &Context) -> bool {
    let count = context.selected.len();
    if count == 0 {
        return false;
    }
    match action {
        Action::Arpeggiate | Action::Strum => chord_groups(notes, &context.selected)
            .iter()
            .any(|g| g.len() >= 2),
        Action::CopyPitch | Action::CopyVibrato | Action::AlignStarts => {
            count >= 2 && context.focus.is_some()
        }
        Action::SamePitch => context.focus.is_some(),
        Action::Distribute => {
            count >= 3
                && notes[*context.selected.last().unwrap()].position_ms
                    > notes[context.selected[0]].position_ms
        }
        Action::Scale => context.scale != MusicalScale::Chromatic,
        _ => true,
    }
}

fn scale_pitch(pitch: &mut UPitchBend, factor: f64) {
    for point in &mut pitch.points {
        point.time_offset_ms *= factor;
    }
    pitch.portamento_start_ms *= factor;
    pitch.portamento_length_ms *= factor;
    pitch.portamento_start_ms = pitch.portamento_start_ms.clamp(-2000.0, 2000.0);
    pitch.portamento_length_ms = pitch.portamento_length_ms.clamp(1.0, 2000.0);
}

fn scale_envelope(envelope: &mut crate::dsp::envelope::UtauEnvelope, factor: f64) {
    envelope.p1 *= factor;
    envelope.p2 *= factor;
    envelope.p3 *= factor;
    envelope.p4 *= factor;
    envelope.p5 *= factor;
    envelope.crossfade_ms *= factor;
}

fn scale_vibrato(vibrato: &mut crate::dsp::pitch::VibratoParam, factor: f64) {
    vibrato.period_ms *= factor;
    vibrato.fade_in_ms *= factor;
    vibrato.normalize();
}

/// Scale authored time coordinates. Automatic oto.ini timing is recalculated
/// from the bank; source-recording offsets remain physical sample positions.
fn scale_note_time(note: &mut UNote, factor: f64) {
    note.duration_ms *= factor;
    scale_pitch(&mut note.pitch_bend, factor);
    scale_envelope(&mut note.envelope, factor);
    note.envelope.normalize(note.duration_ms);
    note.envelope.crossfade_ms = note.envelope.crossfade_ms.min(500.0);
    scale_vibrato(&mut note.vibrato, factor);
    for point in note
        .expressions
        .dynamics_curve
        .iter_mut()
        .chain(&mut note.expressions.growl_curve)
    {
        point.time_offset_ms *= factor;
    }
    for duration in &mut note.phoneme_durations_ms {
        *duration *= factor;
    }
    note.expressions.consonant_timing_offset_ms *= factor;
    note.expressions.preutter_offset_ms *= factor;
    note.expressions.overlap_offset_ms *= factor;
    note.expressions.attack_time_delta_ms *= factor;
    note.expressions.release_time_delta_ms *= factor;
    for item in &mut note.phoneme_overrides {
        for time in [
            &mut item.offset_ms,
            &mut item.preutter_delta_ms,
            &mut item.overlap_delta_ms,
            &mut item.attack_time_delta_ms,
            &mut item.release_time_delta_ms,
            &mut item.consonant_timing_offset_ms,
        ]
        .into_iter()
        .flatten()
        {
            *time *= factor;
        }
        if let Some(envelope) = &mut item.envelope {
            scale_envelope(envelope, factor);
        }
        if let Some(vibrato) = &mut item.vibrato {
            scale_vibrato(vibrato, factor);
        }
        if let Some(pitch) = &mut item.pitch_bend {
            scale_pitch(pitch, factor);
        }
        item.normalize(note.duration_ms);
    }
}

fn build_preview(session: &Session) -> Result<Preview, &'static str> {
    let Session {
        action,
        source,
        context,
        parameters: p,
    } = session;
    if !enabled(*action, source, context) {
        return Err("selection");
    }
    let selected = &context.selected;
    let first = source[selected[0]].position_ms;
    let last = source[*selected.last().unwrap()].position_ms;
    let end = selected
        .iter()
        .map(|&i| source[i].position_ms + source[i].duration_ms)
        .fold(first, f64::max);
    let mut result = source.clone();
    let mut selected_after = selected.clone();
    if *action == Action::Repeat {
        if !(1..=8).contains(&p.copies) || end <= first {
            return Err("range");
        }
        selected_after.clear();
        for copy in 1..=p.copies {
            for &index in selected {
                let mut note = source[index].clone();
                note.position_ms += (end - first) * copy as f64;
                selected_after.push(result.len());
                result.push(note);
            }
        }
    } else {
        let focused = context.focus.map(|index| &source[index]);
        let mut staggered = std::collections::HashMap::new();
        if matches!(action, Action::Arpeggiate | Action::Strum) {
            let step = if *action == Action::Strum {
                p.strum_ms
            } else {
                p.step_ms
            };
            if !step.is_finite() || step < 0.0 {
                return Err("range");
            }
            for mut group in chord_groups(source, selected) {
                group.sort_by_key(|&index| (source[index].midi_key(), index));
                if p.descending {
                    group.reverse();
                }
                let origin = group
                    .iter()
                    .map(|&i| source[i].position_ms)
                    .fold(f64::INFINITY, f64::min);
                for (order, index) in group.into_iter().enumerate() {
                    staggered.insert(index, origin + order as f64 * step);
                }
            }
        }
        for (order, &index) in selected.iter().enumerate() {
            let note = &mut result[index];
            match action {
                Action::Stretch => {
                    let factor = p.percent / 100.0;
                    if !factor.is_finite() || !(0.5..=2.0).contains(&factor) {
                        return Err("range");
                    }
                    note.position_ms = first + (note.position_ms - first) * factor;
                    scale_note_time(note, factor);
                }
                Action::Arpeggiate | Action::Strum => note.position_ms = staggered[&index],
                Action::Scale => {
                    let pitch = note.midi_key();
                    let closest = (context.min_midi..=context.max_midi)
                        .filter(|&midi| context.scale.is_in_scale(context.root, midi))
                        .min_by_key(|&midi| ((i16::from(midi) - i16::from(pitch)).abs(), midi));
                    if let Some(midi) = closest {
                        note.set_midi_key(midi);
                    }
                }
                Action::CopyPitch if Some(index) != context.focus => {
                    let source_note = focused.ok_or("selection")?;
                    note.pitch_bend = source_note.pitch_bend.clone();
                    scale_pitch(
                        &mut note.pitch_bend,
                        note.duration_ms / source_note.duration_ms,
                    );
                }
                Action::CopyVibrato if Some(index) != context.focus => {
                    note.vibrato = focused.ok_or("selection")?.vibrato.clone();
                }
                Action::DynamicsRamp => {
                    if !p.start_db.is_finite() || !p.end_db.is_finite() {
                        return Err("range");
                    }
                    let fraction = if last > first {
                        (note.position_ms - first) / (last - first)
                    } else {
                        0.0
                    };
                    let value = ((p.start_db + (p.end_db - p.start_db) * fraction) * 10.0)
                        .clamp(-240.0, 120.0);
                    let delta = value - note.expressions.dynamics;
                    note.expressions.dynamics = value;
                    for point in &mut note.expressions.dynamics_curve {
                        point.value = (point.value + delta).clamp(-240.0, 120.0);
                    }
                    for item in &mut note.phoneme_overrides {
                        if let Some(value) = &mut item.dynamics {
                            *value = (*value + delta).clamp(-240.0, 120.0);
                        }
                    }
                }
                Action::Distribute => {
                    note.position_ms =
                        first + (last - first) * order as f64 / (selected.len() - 1) as f64
                }
                Action::AlignStarts => note.position_ms = focused.ok_or("selection")?.position_ms,
                _ => {}
            }
        }
    }
    if result.iter().any(|note| {
        !note.position_ms.is_finite()
            || note.position_ms < 0.0
            || !note.duration_ms.is_finite()
            || note.duration_ms < 1.0
    }) {
        return Err("range");
    }
    let affected: Vec<_> = result
        .iter()
        .enumerate()
        .filter_map(|(index, note)| (source.get(index) != Some(note)).then_some(index))
        .collect();
    let mut selected_mask = vec![false; source.len()];
    for &index in selected {
        selected_mask[index] = true;
    }
    let mut collisions = 0;
    for &index in &affected {
        let a = &result[index];
        for (other_index, b) in source.iter().enumerate() {
            if selected_mask[other_index] {
                continue;
            }
            // Flag newly introduced collisions, rather than blocking a preexisting one.
            let intersects = |a: &UNote, b: &UNote| {
                a.position_ms < b.position_ms + b.duration_ms - 0.01
                    && b.position_ms < a.position_ms + a.duration_ms - 0.01
            };
            if intersects(a, b) && !source.get(index).is_some_and(|old| intersects(old, b)) {
                collisions += 1;
            }
        }
    }
    // Keep the sequence chronological for phonemizer context and connected
    // pitch drawing. Carry selection/preview identities through the permutation.
    let focus = context
        .focus
        .filter(|index| selected_after.contains(index))
        .or_else(|| selected_after.first().copied());
    let mut indexed: Vec<_> = result.into_iter().enumerate().collect();
    indexed.sort_by(|(a_index, a), (b_index, b)| {
        a.position_ms
            .total_cmp(&b.position_ms)
            .then(a_index.cmp(b_index))
    });
    let mut remap = vec![0; indexed.len()];
    for (new_index, (old_index, _)) in indexed.iter().enumerate() {
        remap[*old_index] = new_index;
    }
    let focus_after = focus.map(|index| remap[index]);
    let selected_after = selected_after
        .into_iter()
        .map(|index| remap[index])
        .collect();
    let affected = affected.into_iter().map(|index| remap[index]).collect();
    let result = indexed.into_iter().map(|(_, note)| note).collect();
    Ok(Preview {
        source: source.clone(),
        result,
        selected_after,
        focus_after,
        affected,
        part: context.part,
        collisions,
        action: *action,
    })
}

/// The batch strip is contextual: shown only with selected notes or while a
/// transformation preview is open (so Apply/Cancel stay reachable).
fn strip_visible(context: &Context, session_active: bool) -> bool {
    session_active || !context.selected.is_empty()
}

pub(crate) fn draw_toolbar(
    ui: &mut egui::Ui,
    notes: &[UNote],
    state: &mut PianoRollState,
    theme: &ThemeConfig,
    lang: AppLanguage,
    grid_step_ms: f64,
) {
    // Undoing a repetition can remove the selected copies. Never retain stale
    // indices or let a later action silently target a different note.
    state
        .selected_note_indices
        .retain(|&index| index < notes.len());
    if state
        .selected_note_index
        .is_some_and(|index| index >= notes.len())
    {
        state.selected_note_index = None;
    }
    let context = Context::capture(notes, state);
    let mut tools = std::mem::take(&mut state.batch_tools);
    if tools.session.as_ref().is_some_and(|s| {
        s.source != notes
            || s.context.selected != context.selected
            || s.context.focus != context.focus
            || s.context.part != context.part
            || s.context.scale != context.scale
            || s.context.root != context.root
    }) {
        tools.session = None;
        tools.preview = None;
        tools.message = lang
            .tr(
                "Prévia cancelada: a parte, as notas ou a seleção mudaram.",
                "Preview cancelled: the part, notes or selection changed.",
            )
            .into();
    }
    // Contextual strip: batch tools only take vertical space while there is
    // something to act on (a selection) or a transformation in progress.
    if !strip_visible(&context, tools.session.is_some()) {
        tools.message.clear();
        state.batch_tools = tools;
        return;
    }
    ui.push_id("piano_roll_batch_tools_strip", |ui| {
        egui::Frame::none().fill(theme.bg_header_c32()).inner_margin(egui::Margin::symmetric(8.0, 4.0)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{} · {}",
                        lang.tr("LOTE", "BATCH"),
                        context.selected.len()
                    ))
                    .size(8.5)
                    .strong()
                    .color(theme.accent_c32()),
                )
                .on_hover_text(lang.tr(
                    "Ferramentas de lote para as notas selecionadas",
                    "Batch tools for the selected notes",
                ));
                ui.separator();
                for action in Action::ALL {
                    if matches!(action, Action::Repeat | Action::Scale | Action::Distribute) {
                        ui.label(egui::RichText::new(match action {
                            Action::Repeat => lang.tr("CRIAR", "CREATE"),
                            Action::Scale => lang.tr("AFINAR", "TUNE"),
                            _ => lang.tr("ORGANIZAR", "ORGANIZE"),
                        }).size(8.5).color(theme.text_muted_c32()));
                    }
                    let active = tools.session.as_ref().is_some_and(|s| s.action == action);
                    let response = ui.add_enabled(enabled(action, notes, &context), egui::Button::new(
                        egui::RichText::new(action.label(lang)).size(10.0)
                    ).selected(active)).on_hover_text(action.tooltip(lang)).on_disabled_hover_text(lang.tr(
                        "Selecione notas válidas. Cópias e alinhamento exigem uma nota em foco; arpejo e strum exigem notas simultâneas; ajuste à escala exige uma escala não cromática.",
                        "Select valid notes. Copy and align need a focused note; arpeggio and strum need simultaneous notes; scale fitting needs a non-chromatic scale.",
                    ));
                    if response.clicked() {
                        tools.message.clear();
                        tools.preview = None;
                        tools.allow_overlap = false;
                        if action.is_selection() {
                            let selection: Vec<_> = if action == Action::SamePitch {
                                let midi = notes[context.focus.unwrap()].midi_key();
                                notes.iter().enumerate().filter_map(|(i, note)| (note.midi_key() == midi).then_some(i)).collect()
                            } else {
                                (0..notes.len()).filter(|i| !context.selected.contains(i)).collect()
                            };
                            state.selected_note_index = context.focus.filter(|i| selection.contains(i)).or_else(|| selection.first().copied());
                            state.selected_note_indices = selection.into_iter().collect();
                            tools.session = None;
                        } else if active {
                            tools.session = None;
                        } else {
                            let parameters = Parameters {
                                step_ms: grid_step_ms,
                                start_db: notes[context.selected[0]].expressions.dynamics * 0.1,
                                end_db: notes[*context.selected.last().unwrap()].expressions.dynamics * 0.1,
                                ..Default::default()
                            };
                            tools.session = Some(Session { action, source: notes.to_vec(), context: context.clone(), parameters });
                        }
                    }
                }
            });
            let mut apply = false;
            let mut cancel = false;
            if let Some(session) = &mut tools.session {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.strong(session.action.label(lang));
                    ui.label(format!("{} {}", session.context.selected.len(), lang.tr("notas", "notes")));
                    match session.action {
                        Action::Repeat => { ui.add(egui::DragValue::new(&mut session.parameters.copies).range(1..=8).prefix(lang.tr("Repetições: ", "Repeats: "))); }
                        Action::Stretch => { ui.add(egui::Slider::new(&mut session.parameters.percent, 50.0..=200.0).suffix(" %")); }
                        Action::Arpeggiate | Action::Strum => {
                            ui.selectable_value(&mut session.parameters.descending, false, lang.tr("Grave → agudo", "Low → high"));
                            ui.selectable_value(&mut session.parameters.descending, true, lang.tr("Agudo → grave", "High → low"));
                            if session.action == Action::Strum {
                                ui.add(egui::DragValue::new(&mut session.parameters.strum_ms).range(0.0..=100.0).suffix(" ms"));
                            } else {
                                ui.add(egui::DragValue::new(&mut session.parameters.step_ms).range(1.0..=4000.0).suffix(" ms"));
                            }
                        }
                        Action::DynamicsRamp => {
                            ui.label(lang.tr("De", "From"));
                            ui.add(egui::DragValue::new(&mut session.parameters.start_db).speed(0.1).range(-24.0..=12.0).suffix(" dB"));
                            ui.label(lang.tr("até", "to"));
                            ui.add(egui::DragValue::new(&mut session.parameters.end_db).speed(0.1).range(-24.0..=12.0).suffix(" dB"));
                        }
                        _ => {}
                    }
                    if let Some(focus) = session.context.focus.filter(|_| matches!(session.action, Action::CopyPitch | Action::CopyVibrato | Action::AlignStarts)) {
                        ui.label(format!("{}: {} · {}", lang.tr("Origem", "Source"), session.source[focus].lyric, session.source[focus].pitch));
                    }
                });
                if tools.preview.is_none() || tools.preview_parameters.as_ref() != Some(&session.parameters) {
                    tools.preview = build_preview(session).ok();
                    tools.preview_parameters = Some(session.parameters.clone());
                }
                match tools.preview.as_ref() {
                    Some(preview) => {
                        ui.horizontal_wrapped(|ui| {
                            if preview.collisions > 0 {
                                ui.colored_label(theme.warning_c32(), format!("{} {}", preview.collisions, lang.tr("colisões novas fora da seleção", "new collisions outside selection")));
                                ui.checkbox(&mut tools.allow_overlap, lang.tr("Permitir sobreposições", "Allow overlaps"));
                            }
                            ui.label(format!("{} {}", preview.affected.len(), lang.tr("notas na prévia", "notes in preview")));
                            apply = ui.add_enabled(!preview.affected.is_empty() && (preview.collisions == 0 || tools.allow_overlap), egui::Button::new(lang.tr("Aplicar", "Apply"))).clicked();
                            cancel = ui.button(lang.tr("Cancelar", "Cancel")).clicked();
                        });
                        if session.action == Action::DynamicsRamp {
                            ui.label(format!("{:+.1} dB → {:+.1} dB", session.parameters.start_db, session.parameters.end_db));
                        }
                    }
                    None => {
                        ui.colored_label(theme.warning_c32(), lang.tr("Parâmetros ou seleção inválidos para esta transformação.", "Invalid parameters or selection for this transformation."));
                        cancel = ui.button(lang.tr("Cancelar", "Cancel")).clicked();
                    }
                }
            }
            if !tools.message.is_empty() { ui.label(&tools.message); }
            if tools.session.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape)) { cancel = true; }
            if apply { tools.pending = tools.preview.take(); tools.session = None; }
            if cancel { tools.session = None; tools.preview = None; }
        });
    });
    state.batch_tools = tools;
}

pub(crate) fn draw_preview(
    painter: &egui::Painter,
    preview: &Preview,
    timeline_left: f32,
    grid_top: f32,
    px_per_ms: f32,
    row_height: f32,
    min_midi: u8,
    max_midi: u8,
    theme: &ThemeConfig,
) {
    let color = if preview.collisions > 0 {
        theme.warning_c32()
    } else {
        theme.info_c32()
    };
    for &index in &preview.affected {
        let note = &preview.result[index];
        let midi = note.midi_key();
        if midi < min_midi || midi > max_midi {
            continue;
        }
        let left = timeline_left + (note.position_ms * f64::from(px_per_ms)) as f32;
        let right = left + (note.duration_ms * f64::from(px_per_ms)) as f32;
        let top = grid_top + f32::from(max_midi - midi) * row_height + 1.0;
        let rect = Rect::from_min_max(
            Pos2::new(left, top),
            Pos2::new(right, top + row_height - 2.0),
        );
        if !rect.intersects(painter.clip_rect()) {
            continue;
        }
        painter.rect_filled(rect, Rounding::same(3.0), color.linear_multiply(0.22));
        painter.rect_stroke(rect, Rounding::same(3.0), Stroke::new(1.5_f32, color));
        if matches!(
            preview.action,
            Action::CopyPitch | Action::CopyVibrato | Action::Stretch
        ) {
            let previous = index.checked_sub(1).and_then(|i| preview.result.get(i));
            let curve = note.pitch_bend.effective_points(
                previous.map(UNote::midi_key),
                midi,
                previous.is_some_and(|p| {
                    (p.position_ms + p.duration_ms - note.position_ms).abs() <= 1.0
                }),
            );
            let start = curve.first().map_or(0.0, |p| p.time_offset_ms.min(0.0));
            let mut points = Vec::new();
            for sample in 0..=64 {
                let t = start + (note.duration_ms - start) * sample as f64 / 64.0;
                let cents =
                    crate::dsp::pitch_bend::PitchBendSolver::get_pitch_offset_cents(t, &curve)
                        + note.vibrato.pitch_offset_cents_at(t, note.duration_ms)
                        + note.expressions.pitch_delta;
                points.push(Pos2::new(
                    left + (t * f64::from(px_per_ms)) as f32,
                    rect.center().y - (cents / 100.0) as f32 * row_height,
                ));
            }
            painter.add(egui::Shape::line(points, Stroke::new(1.3_f32, color)));
        }
        if preview.action == Action::DynamicsRamp {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("{:+.1} dB", note.expressions.dynamics * 0.1),
                egui::FontId::proportional(10.0),
                theme.text_primary_c32(),
            );
        }
    }
}

impl PianoRollState {
    fn discard_note_interactions(&mut self) {
        self.editing_lyric_index = None;
        self.editing_phoneme_index = None;
        self.dragging_note_idx = None;
        self.creating_note_idx = None;
        self.drag_start_pos = None;
        self.note_original_states.clear();
        self.marquee_start = None;
        self.marquee_current = None;
        self.properties_window_for_note = None;
        self.property_edit_snapshot = None;
        self.property_project_snapshot = None;
        self.context_menu_note_idx = None;
        self.context_menu_pos = None;
        self.dragging_envelope_pt = None;
        self.dragging_phoneme_envelope_pt = None;
        self.dragging_pitch_pt = None;
        self.dragging_phoneme_handle = None;
        self.dragging_subphoneme_boundary = None;
        self.dragging_diffsinger_phone_onset = None;
        self.pitch_vibrato_gesture = None;
        self.pitch_line_start = None;
        self.pitch_brush_raw_stroke.clear();
        self.vibrato_popover_note_idx = None;
        self.continuous_edit_dirty = false;
    }

    /// Project history restores notes, not index-based UI identities.
    pub(crate) fn reset_after_history_restore(&mut self) {
        self.discard_note_interactions();
        self.selected_note_index = None;
        self.selected_note_indices.clear();
        self.batch_tools = BatchToolState::default();
        self.phoneme_cache_hash = 0;
        self.phoneme_cache.clear();
        self.note_phonemes_cache.clear();
        self.rendered_waveform_peaks.clear();
    }
}

impl crate::gui::KamafeuStudioApp {
    pub(crate) fn apply_piano_roll_batch_preview(&mut self) {
        let Some(preview) = self.piano_roll_state.batch_tools.pending.take() else {
            return;
        };
        if self.piano_roll_state.active_part_index != preview.part
            || self.current_notes() != preview.source
        {
            self.transport_state.status_message = self
                .config
                .language
                .tr(
                    "Prévia cancelada: as notas mudaram.",
                    "Preview cancelled: notes changed.",
                )
                .into();
            return;
        }
        if preview.affected.is_empty() {
            return;
        }
        self.pause_audio();
        self.pending_edit_snapshot = None;
        self.push_history();
        *self.current_notes_mut() = preview.result;
        self.piano_roll_state.selected_note_indices = preview.selected_after.into_iter().collect();
        self.piano_roll_state.selected_note_index = preview.focus_after;
        self.piano_roll_state.discard_note_interactions();
        self.piano_roll_state.phoneme_cache_hash = 0;
        self.piano_roll_state.phoneme_cache.clear();
        self.piano_roll_state.note_phonemes_cache.clear();
        self.piano_roll_state.rendered_waveform_peaks.clear();
        self.preview_waveform_cache_hash = 0;
        self.is_dirty = true;
        self.transport_state.status_message = format!(
            "{} · {} {}",
            preview.action.label(self.config.language),
            preview.affected.len(),
            self.config.language.tr("notas alteradas", "notes changed")
        );
    }
}

#[cfg(test)]
mod tests;
