//! Lightweight progression context used while producing `RomanizedChord`s.
//!
//! This is intentionally not the final probabilistic sequence model. Its job
//! is to provide deterministic, backwards-compatible hints to the romanizer:
//! semantic neighbors, effective roots, II-V markers, resolution markers, and
//! accidental preferences. The richer set of competing interpretations is
//! retained separately and later exposed through the analysis lattice.

use crate::analysis::ordinary::{HarmonyObservation, infer_ordinary_interpretations};
use crate::analysis::{
    BlackadderContext, DominantRelation, HarmonicClassification, HarmonicInterpretation,
    HarmonicRole, HarmonicSource, InterpretationFamily, ScoreEvidence, TonalMode, TonalPerspective,
    TonalScope, blackadder_bass, has_exact_blackadder_shape,
};
use crate::domain::{
    Degree, ParsedChord, ParsedSymbol, ProgressionItem, QualityClass, RomanDegree, SeventhQuality,
    SpelledNote,
};
use crate::interpreter::{ChordInterpreter, FunctionalRole, HybridCandidate, HybridKind};
use crate::profile::{BehaviorProfile, KeyBoundaryPolicy, NoChordPolicy};
use crate::speller::{
    calc_degree_base, degree_from_spelling, degree_in_key, semitone_distance, spell_chord_tone,
    spell_degree_note, spell_pitch_class, target_accidental_preference,
};
use crate::structure;

#[derive(Clone, Debug)]
pub(crate) struct AnalysisNode {
    /// Root used for progression motion. For a functional slash chord this can
    /// differ from the written upper-structure root and from the slash bass.
    pub effective_root: SpelledNote,
    /// Caller-supplied/global key for this event. A detected applied cadence
    /// keeps this value and places its temporary center in `perspective`.
    pub tonic: SpelledNote,
    /// Mode of the global key hypothesis currently being evaluated.  This is
    /// distinct from `tonal_mode`, which describes the observed chord/target.
    pub global_mode: TonalMode,
    /// Coarse functional flags used only by deterministic progression rules.
    pub is_dominant: bool,
    pub is_minor: bool,
    pub is_diminished: bool,
    pub is_tonic_quality: bool,
    pub quality: QualityClass,
    pub seventh: Option<SeventhQuality>,
    pub tonal_mode: TonalMode,
    /// Read as a sus chord on its bass (Am7/D as D9sus4), which has no third.
    pub is_sus_on_bass: bool,
    /// All local slash/hybrid readings are retained even though the fields
    /// above summarize the current 1-best reading.
    pub hybrid_candidates: Vec<HybridCandidate>,
    /// The exact hybrid member selected by a detected constant-structure run.
    /// The final renderer may respell this root enharmonically, so consumers
    /// match its pitch class while retaining the original spelling as evidence.
    pub constant_structure_member: Option<(HybridKind, SpelledNote)>,
    /// Scored, mutually competing meanings for ordinary chords.  The union of
    /// their classifications remains available below for annotation clients,
    /// while the lattice materializes these entries as distinct states.
    pub harmonic_interpretations: Vec<HarmonicInterpretation>,
    pub harmonic_classifications: Vec<HarmonicClassification>,
    pub is_ii_v_start: bool,
    pub is_resolution_target: bool,
    pub resolution_type: Option<ResolutionKind>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ResolutionKind {
    Perfect,
    Semitone,
    Backdoor,
    LeadingTone,
    Deceptive,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ContextHint {
    pub prefer_sharps: Option<bool>,
    pub node: Option<AnalysisNode>,
    /// Functional target supplied to local hybrid analysis. Usually this is
    /// the next chord with its effective root substituted. A Blackadder chord
    /// may look through one prolonging dominant to its confirmed target.
    pub hybrid_target_chord: Option<ParsedChord>,
}

#[derive(Clone, Debug)]
pub(crate) struct ContextAnalysis {
    /// One entry per input event, including N.C. and explicit boundaries.
    pub hints: Vec<ContextHint>,
    /// Semantic chord neighbors. Transparent N.C. events have no node of their
    /// own but do not necessarily interrupt these links.
    pub previous_chord: Vec<Option<usize>>,
    pub next_chord: Vec<Option<usize>>,
}

/// Derive deterministic context without changing event alignment.
///
/// The function performs four small passes rather than one stateful loop. This
/// makes the data dependency explicit: neighbor links -> local nodes ->
/// progression markers -> spelling hints.
pub(crate) fn analyze_global_context(
    items: &[ProgressionItem],
    interpreter: &ChordInterpreter,
    default_tonic: SpelledNote,
    default_mode: TonalMode,
    key_boundary_policy: KeyBoundaryPolicy,
    no_chord_policy: NoChordPolicy,
) -> ContextAnalysis {
    // Phase 1: establish which chord is musically adjacent to which other
    // chord. Raw array adjacency is insufficient because N.C. can be
    // transparent and explicit boundaries must never be crossed.
    let (previous_chord, next_chord) =
        build_neighbors(items, default_tonic, key_boundary_policy, no_chord_policy);

    // Phase 2: produce context-aware local analyses from right to left. The
    // dependency points only toward the following chord, so this order lets a
    // predecessor see that chord's already selected effective root. A
    // functional slash chord's written upper root is not necessarily the root
    // that harmony resolves to (`B/C#`, for example, functions from C#).
    // Keep the previous chord's written root: Blackadder repetition rules
    // intentionally track its upper structure. Python019 deliberately
    // preserves context-free pre-analysis.
    let mut nodes: Vec<Option<AnalysisNode>> = vec![None; items.len()];
    for index in (0..items.len()).rev() {
        let item = &items[index];
        let Some(chord) = item.chord() else {
            continue;
        };
        let contextual_previous = if interpreter.behavior() == BehaviorProfile::StrictV1 {
            previous_chord[index].and_then(|previous| items[previous].chord())
        } else {
            None
        };
        let contextual_next = if interpreter.behavior() == BehaviorProfile::StrictV1 {
            blackadder_prolongation_target(index, items, &nodes, &next_chord)
                .or_else(|| past_passing_diminished(index, items, &nodes, &next_chord))
                .or_else(|| {
                    effective_chord(next_chord[index]?, items, &nodes, is_blackadder(chord))
                })
        } else {
            None
        };
        nodes[index] = Some(pre_analyze(
            chord,
            item_tonic(item, default_tonic),
            default_mode,
            contextual_previous,
            contextual_next.as_ref(),
            interpreter,
        ));
    }

    // Phase 3: annotate pairwise and three-chord patterns on the already
    // chosen effective roots. This avoids recomputing slash interpretation in
    // a second, potentially inconsistent pass.
    detect_ii_v_and_resolutions(&mut nodes, &next_chord, interpreter.behavior());

    // Phase 3b: generate competing meanings for ordinary chromatic chords.
    // This is separated from cadence detection because modal source, local
    // function, and linear voice-leading are independent analytical axes.
    if interpreter.behavior() == BehaviorProfile::StrictV1 {
        detect_ordinary_interpretations(&mut nodes, &previous_chord, &next_chord);
        detect_minor_third_constant_structures(&mut nodes, &previous_chord, &next_chord);
    }

    // Phase 4: derive a display-spelling preference. This affects whether a
    // chromatic pitch is rendered as, for example, #IV or bV; it never changes
    // the pitch class or removes alternate spellings.
    // Worked out from the last chord back: a chord repeated before it moves on
    // takes the preference of the repetition that does move on.
    let mut hints = vec![ContextHint::default(); nodes.len()];
    for index in (0..nodes.len()).rev() {
        hints[index] = {
            let Some(node) = nodes[index].clone() else {
                continue;
            };
            let mut prefer_sharps = None;

            if let Some(next) = next_node(index, &nodes, &next_chord) {
                match semitone_distance(next.effective_root, node.effective_root) {
                    // Rising a semitone, a diminished chord leads up as a
                    // sharp (C#dim7 Dm7), another is the flat of a borrowed
                    // degree (Eb E7, Abm7 Am7 in C).  A minor chord on the
                    // tritone has no such degree: F#m7 Gm7 in C is #iv7, the
                    // ii of III, not Gbm7.
                    1 if node.is_diminished => prefer_sharps = Some(true),
                    1 if node.is_minor
                        && semitone_distance(node.effective_root, node.tonic) == 6 => {}
                    // A minor chord rising to a major one is the iii of the
                    // IV it leads to (F#m7 G#m7 AM7 in G, from E): on the
                    // letter below that chord's, not Abm7.  The bVII minor is a
                    // degree of its own, and a chord that only turned minor
                    // (Bb/D Bbm/Db B) keeps its name.
                    1 if node.is_minor
                        && next.is_tonic_quality
                        && next.quality == QualityClass::Major
                        && semitone_distance(node.effective_root, node.tonic) != 10
                        && !previous_chord[index]
                            .and_then(|previous| nodes[previous].as_ref())
                            .is_some_and(|previous| {
                                semitone_distance(previous.effective_root, node.effective_root) == 0
                            }) =>
                    {
                        let wanted = spell_pitch_class(
                            next.effective_root.letter.shift(6),
                            node.effective_root.pitch_class(),
                        );
                        prefer_sharps = Some(
                            wanted.accidental.abs() < 2
                                && degree_from_spelling(wanted, node.tonic).accidental > 0,
                        );
                    }
                    1 => prefer_sharps = Some(false),
                    11 => prefer_sharps = Some(false),
                    _ => {}
                }
            }

            // A cadence target is stronger spelling evidence than a simple
            // semitone motion. For II-V-I, look through the dominant to I.
            let target = if node.is_ii_v_start {
                next_chord[index]
                    .and_then(|dominant| next_chord[dominant])
                    .and_then(|target| nodes[target].as_ref())
                    // `is_ii_v_start` also describes an unresolved ii-V pair.
                    // Its following chord must not impose an unrelated sharp/
                    // flat preference unless the dominant actually resolves.
                    .filter(|target| target.is_resolution_target)
            } else if node.is_dominant {
                next_node(index, &nodes, &next_chord)
                    .filter(|next| semitone_distance(next.effective_root, node.effective_root) == 5)
            } else {
                None
            };
            if let Some(target) = target {
                // Spelled as the ii or V of the target's own name: D7 before G
                // in E is the V of G, bVII7, not #VI7 (C##7) for G's letter
                // leaning sharp.  Only a degree on the scale (no accidental)
                // falls back to the target's leaning.
                let wanted = if node.is_ii_v_start {
                    // The ii a fourth below its dominant (the related ii) is
                    // named from the dominant as the dominant is named, a
                    // perfect fourth below it: Gbm7 Cb7 Bb in F, not F#m7;
                    // G#m7 C#7 C in D, not Abm7 (an augmented third under
                    // the C#7).  The ii of the target before a subV is a
                    // step above the target, on the letter of the subV named
                    // from the target: Fbm7 Eb7 Ebb in Db, not Em7.
                    let dominant_index = next_chord[index];
                    let dominant = dominant_index.and_then(|dominant| nodes[dominant].as_ref());
                    dominant.and_then(|dominant| {
                        // only a dominant that goes to the target: any other
                        // keeps the target's leaning below
                        let letters_up =
                            match semitone_distance(dominant.effective_root, target.effective_root)
                            {
                                7 => 4,
                                1 => 1,
                                _ => return None,
                            };
                        let (named, ii_letters_up) =
                            match semitone_distance(dominant.effective_root, node.effective_root) {
                                5 => (
                                    spell_degree_note(
                                        calc_degree_base(
                                            semitone_distance(
                                                dominant.effective_root,
                                                dominant.tonic,
                                            ),
                                            hints[dominant_index?].prefer_sharps,
                                        ),
                                        dominant.tonic,
                                    ),
                                    4,
                                ),
                                11 => (
                                    spell_pitch_class(
                                        target.effective_root.letter.shift(letters_up),
                                        dominant.effective_root.pitch_class(),
                                    ),
                                    0,
                                ),
                                _ => return None,
                            };
                        Some(spell_pitch_class(
                            named.letter.shift(ii_letters_up),
                            node.effective_root.pitch_class(),
                        ))
                    })
                } else {
                    Some(spell_pitch_class(
                        target.effective_root.letter.shift(4),
                        node.effective_root.pitch_class(),
                    ))
                };
                let preference = match wanted.map(|wanted| degree_from_spelling(wanted, node.tonic))
                {
                    Some(degree) if degree.accidental > 0 => Some(true),
                    Some(degree) if degree.accidental < 0 => Some(false),
                    _ => target_accidental_preference(target.effective_root),
                };
                if let Some(preference) = preference {
                    prefer_sharps = Some(preference);
                }
            }

            // A diminished chord on the third of the chord it opens into
            // (A#dim7 F#7, G#dim7 E7), or leading up into the bass of the next
            // (A#dim7 Em/B), is named from that note.
            if prefer_sharps.is_none() && node.is_diminished {
                prefer_sharps = next_chord[index].and_then(|next_index| {
                    let next = nodes[next_index].as_ref()?;
                    let next_root = spell_degree_note(
                        calc_degree_base(
                            semitone_distance(next.effective_root, next.tonic),
                            hints[next_index].prefer_sharps,
                        ),
                        next.tonic,
                    );
                    let from_next = semitone_distance(node.effective_root, next_root);
                    if from_next == 4 && (next.is_dominant || next.quality == QualityClass::Major) {
                        let wanted = spell_chord_tone(next_root, from_next);
                        let degree = degree_from_spelling(wanted, node.tonic);
                        return (degree.accidental != 0).then_some(degree.accidental > 0);
                    }
                    let bass = items[next_index].chord()?.bass?;
                    (semitone_distance(bass, node.effective_root) == 1).then_some(true)
                });
            }

            // The same chord again, over the same or another bass (Bbdim7 then
            // A#dim7/E before B, Eb°/Gb then D#° before Em): nothing here
            // decides its spelling, and the one that moves on does.  Without
            // this the first was spelled flat by default and the second by its
            // resolution, one chord under two names.
            if prefer_sharps.is_none() {
                if let Some(next_index) = next_chord[index] {
                    if nodes[next_index]
                        .as_ref()
                        .is_some_and(|next| same_chord_over_any_bass(&node, next))
                    {
                        prefer_sharps = hints[next_index].prefer_sharps;
                    }
                }
            }

            // On the leading tone of the relative minor, a diminished chord is
            // the #v that goes up to vi when the next has that note (A#dim7/G
            // Em in D), the bvi when its root goes down to V (Abdim C/G in C).
            if prefer_sharps.is_none()
                && node.is_diminished
                && semitone_distance(node.effective_root, node.tonic) == 8
                && next_chord[index].is_some_and(|next| {
                    items[next].chord().is_some_and(|next| {
                        rises_into(node.effective_root, next, interpreter.behavior())
                    })
                })
            {
                prefer_sharps = Some(true);
            }

            ContextHint {
                prefer_sharps,
                node: Some(node),
                hybrid_target_chord: blackadder_prolongation_target(
                    index,
                    items,
                    &nodes,
                    &next_chord,
                )
                .or_else(|| past_passing_diminished(index, items, &nodes, &next_chord))
                .or_else(|| {
                    let from_blackadder = items[index].chord().is_some_and(is_blackadder);
                    next_chord[index]
                        .and_then(|next| effective_chord(next, items, &nodes, from_blackadder))
                }),
            }
        };
    }

    ContextAnalysis {
        hints,
        previous_chord,
        next_chord,
    }
}

fn build_neighbors(
    items: &[ProgressionItem],
    default_tonic: SpelledNote,
    key_boundary_policy: KeyBoundaryPolicy,
    no_chord_policy: NoChordPolicy,
) -> (Vec<Option<usize>>, Vec<Option<usize>>) {
    let mut previous = vec![None; items.len()];
    let mut next = vec![None; items.len()];
    let mut last_chord = None;

    // One left-to-right scan is enough to fill both directions: when a new
    // chord arrives, it becomes the previous chord's `next` and remembers the
    // previous index itself.
    for (index, item) in items.iter().enumerate() {
        match &item.symbol {
            // Boundary is unconditional; it represents a section break or a
            // caller-confirmed long silence.
            ParsedSymbol::Boundary { .. } => last_chord = None,
            ParsedSymbol::NoChord { .. } => {
                // N.C. is commonly a rest inside one phrase, so StrictV1's
                // default policy leaves `last_chord` intact.
                if no_chord_policy == NoChordPolicy::Break {
                    last_chord = None;
                }
            }
            ParsedSymbol::Chord(_) => {
                if let Some(previous_index) = last_chord {
                    let key_changed = item_tonic(&items[previous_index], default_tonic)
                        != item_tonic(item, default_tonic);
                    if key_boundary_policy == KeyBoundaryPolicy::Break && key_changed {
                        last_chord = None;
                    }
                }
                if let Some(previous_index) = last_chord {
                    previous[index] = Some(previous_index);
                    next[previous_index] = Some(index);
                }
                last_chord = Some(index);
            }
        }
    }
    (previous, next)
}

/// The same root, quality and seventh: one chord, whatever its bass.
fn same_chord_over_any_bass(current: &AnalysisNode, next: &AnalysisNode) -> bool {
    current.effective_root.pitch_class() == next.effective_root.pitch_class()
        && current.quality == next.quality
        && current.seventh == next.seventh
        && current.tonic.pitch_class() == next.tonic.pitch_class()
}

/// Whether the note goes up a semitone into the chord, and not down into its bass.
fn rises_into(note: SpelledNote, chord: &ParsedChord, behavior: BehaviorProfile) -> bool {
    let above = note.pitch_class().offset(1);
    let bass = chord.bass.unwrap_or(chord.root).pitch_class();
    let in_chord = structure::formula_intervals(chord, behavior).is_some_and(|intervals| {
        intervals.contains(&above.distance_from(chord.root.pitch_class()))
    });
    (in_chord || bass == above) && bass != note.pitch_class().offset(-1)
}

fn item_tonic(item: &ProgressionItem, default_tonic: SpelledNote) -> SpelledNote {
    item.tonic.unwrap_or(default_tonic)
}

fn next_node<'a>(
    index: usize,
    nodes: &'a [Option<AnalysisNode>],
    next_chord: &[Option<usize>],
) -> Option<&'a AnalysisNode> {
    next_chord[index].and_then(|next| nodes[next].as_ref())
}

fn effective_chord(
    index: usize,
    items: &[ProgressionItem],
    nodes: &[Option<AnalysisNode>],
    from_blackadder: bool,
) -> Option<ParsedChord> {
    let mut chord = items[index].chord()?.clone();
    // A Blackadder before a Blackadder hears it as written: which of its
    // readings holds is for its own neighbors to decide, and the one before
    // it moves to the whole set (a dominant on its bass, a neighbor in one
    // whole-tone collection).
    if from_blackadder && is_blackadder(&chord) {
        return Some(chord);
    }
    chord.root = nodes[index].as_ref()?.effective_root;
    Some(chord)
}

fn is_blackadder(chord: &ParsedChord) -> bool {
    blackadder_bass(chord).is_some()
}

/// Look through one dominant only when it prolongs the same tonic target as a
/// bass-rooted Blackadder tritone substitute. This deliberately does not skip
/// a dominant for generic slash chords or half-diminished predominant shapes.
fn blackadder_prolongation_target(
    index: usize,
    items: &[ProgressionItem],
    nodes: &[Option<AnalysisNode>],
    next_chord: &[Option<usize>],
) -> Option<ParsedChord> {
    let chord = items[index].chord()?;
    let bass = chord.bass?;
    if !has_exact_blackadder_shape(chord, bass) {
        return None;
    }

    let dominant_index = next_chord[index]?;
    let dominant = nodes[dominant_index].as_ref()?;
    let target_index = next_chord[dominant_index]?;
    let target = nodes[target_index].as_ref()?;
    let prolongs_dominant = dominant.is_dominant
        && target.is_tonic_quality
        && semitone_distance(target.effective_root, dominant.effective_root) == 5;
    let blackadder_is_substitute = semitone_distance(target.effective_root, bass) == 11;
    if !prolongs_dominant || !blackadder_is_substitute {
        return None;
    }

    effective_chord(target_index, items, nodes, false)
}

/// Look through one diminished chord that only carries a Blackadder's bass
/// down to the relative minor (Caug/F# Fdim7 Em7 in G: F# F E), so that its iiø
/// is read by the chord it goes to, and its bass is not named as the subV of
/// the passing one (Gb).
fn past_passing_diminished(
    index: usize,
    items: &[ProgressionItem],
    nodes: &[Option<AnalysisNode>],
    next_chord: &[Option<usize>],
) -> Option<ParsedChord> {
    let chord = items[index].chord()?;
    let bass = chord.bass?;
    let passing_index = next_chord[index]?;
    let passing = items[passing_index].chord()?;
    let passing_bass = passing.bass.unwrap_or(passing.root);
    let target_index = next_chord[passing_index]?;
    let target = nodes[target_index].as_ref()?;
    let looks_through = has_exact_blackadder_shape(chord, bass)
        && semitone_distance(bass, target.tonic) == 11
        && passing.quality_parsed.class == QualityClass::Diminished
        && semitone_distance(passing_bass, bass) == 11
        && target.quality == QualityClass::Minor
        && semitone_distance(target.effective_root, bass) == 10;
    looks_through.then(|| effective_chord(target_index, items, nodes, false))?
}

fn pre_analyze(
    chord: &ParsedChord,
    tonic: SpelledNote,
    global_mode: TonalMode,
    previous_chord: Option<&ParsedChord>,
    next_chord: Option<&ParsedChord>,
    interpreter: &ChordInterpreter,
) -> AnalysisNode {
    // Candidate generation is lossless: both Blackadder and half-diminished
    // readings, for example, remain available to the later lattice.
    let hybrid_candidates = if interpreter.behavior() == BehaviorProfile::StrictV1 {
        interpreter.analyze_slash_candidates_with_context(
            chord,
            BlackadderContext {
                tonic: Some(tonic),
                previous_chord,
                next_chord,
                observations: None,
            },
        )
    } else {
        interpreter.analyze_slash_candidates(chord, next_chord)
    };

    // Context metadata still needs one effective root. Select the highest
    // intrinsic score as a convenience view, but do not discard the vector.
    // A future sequence model may choose a different candidate globally.
    let mut analysis = hybrid_candidates
        .first()
        .map(|candidate| candidate.analysis.clone())
        .unwrap_or_default();
    let mut best_score = hybrid_candidates
        .first()
        .map_or(f64::NEG_INFINITY, |candidate| {
            interpreter.contextual_candidate_score(candidate, next_chord, Some(tonic))
        });
    for candidate in hybrid_candidates.iter().skip(1) {
        let score = interpreter.contextual_candidate_score(candidate, next_chord, Some(tonic));
        if score > best_score {
            analysis = candidate.analysis.clone();
            best_score = score;
        }
    }
    let mut effective_root = chord.root;

    if interpreter.behavior() == BehaviorProfile::StrictV1 {
        // Strict candidates state their functional root directly. In a
        // secondary-dominant-third-in-bass reading this is the dominant root,
        // not the written augmented root and not necessarily the bass.
        if let Some(root) = analysis.effective_root {
            effective_root = root;
        }
    } else if analysis.is_hybrid
        && matches!(
            analysis.kind,
            HybridKind::SusFourNine
                | HybridKind::SusFourSevenFlatNine
                | HybridKind::SecondaryDominantThirdInBass
        )
    {
        if let Some(bass) = chord.bass {
            effective_root = bass;
        }
    }

    let is_dominant = structure::is_dominant_for(chord, interpreter.behavior())
        || (interpreter.behavior() == BehaviorProfile::StrictV1
            && analysis.functional_role == Some(FunctionalRole::Dominant))
        || matches!(
            analysis.kind,
            HybridKind::SusFourNine
                | HybridKind::SusFourSevenFlatNine
                | HybridKind::SecondaryDominantThirdInBass
        );
    let is_minor = structure::is_minor_for(chord, interpreter.behavior());
    let is_diminished = structure::is_diminished_for(chord, interpreter.behavior())
        || (interpreter.behavior() == BehaviorProfile::StrictV1
            && analysis.functional_role == Some(FunctionalRole::HalfDiminished));

    AnalysisNode {
        effective_root,
        tonic,
        global_mode,
        is_dominant,
        is_minor,
        is_diminished,
        is_tonic_quality: structure::is_tonic_for(chord, interpreter.behavior()),
        quality: chord.quality_parsed.class,
        seventh: chord.quality_parsed.seventh,
        tonal_mode: tonal_mode(chord),
        is_sus_on_bass: matches!(
            analysis.kind,
            HybridKind::SusFourNine | HybridKind::SusFourSevenFlatNine
        ),
        hybrid_candidates,
        constant_structure_member: None,
        harmonic_interpretations: Vec::new(),
        harmonic_classifications: Vec::new(),
        is_ii_v_start: false,
        is_resolution_target: false,
        resolution_type: None,
    }
}

fn detect_ii_v_and_resolutions(
    nodes: &mut [Option<AnalysisNode>],
    next_chord: &[Option<usize>],
    behavior: BehaviorProfile,
) {
    for current_index in 0..nodes.len() {
        let Some(next_index) = next_chord[current_index] else {
            continue;
        };
        let Some(current) = nodes[current_index].clone() else {
            continue;
        };
        let Some(next) = nodes[next_index].clone() else {
            continue;
        };
        // All motions are measured from current to next in pitch-class space.
        // `5` means the target is a perfect fourth above, i.e. the usual
        // dominant-to-tonic root motion; `11` means one semitone down.
        let distance = semitone_distance(next.effective_root, current.effective_root);
        let marks_ii_v =
            distance == 5 && (current.is_minor || current.is_diminished) && next.is_dominant;
        let dominant_relation = if current.is_dominant && distance == 5 && next.is_tonic_quality {
            Some(DominantRelation::FifthRelated)
        } else if current.is_dominant && distance == 11 && next.is_tonic_quality {
            Some(DominantRelation::TritoneSubstitute)
        } else if current.is_dominant
            && distance == 2
            && next.is_tonic_quality
            // A bare diatonic V7-vi motion (for example G7-Am in C) is much
            // more naturally a deceptive cadence than a local backdoor. The
            // deterministic text-only rule therefore confirms backdoor only
            // at the global tonic. A future sequence scorer may reintroduce a
            // local backdoor candidate when a longer tonicization supports it.
            && next.effective_root.pitch_class() == current.tonic.pitch_class()
        {
            Some(DominantRelation::Backdoor)
        } else if behavior == BehaviorProfile::StrictV1
            && diminished_can_resolve_as_leading_tone(&current, &next)
        {
            // A fully diminished seventh is rotationally symmetric. Any of
            // its four notes can be spelled as the leading tone, so bIII°7 ->
            // V may be the same sounding collection as #IV°7 -> V. Triads and
            // half-diminished sevenths retain the written-root semitone check.
            Some(DominantRelation::LeadingTone)
        } else {
            None
        };
        let resolution = dominant_relation.map(|relation| match relation {
            DominantRelation::FifthRelated => ResolutionKind::Perfect,
            DominantRelation::TritoneSubstitute => ResolutionKind::Semitone,
            DominantRelation::Backdoor => ResolutionKind::Backdoor,
            DominantRelation::LeadingTone => ResolutionKind::LeadingTone,
        });

        // Compute both decisions with immutable borrows first, then mutate the
        // nodes. Besides satisfying Rust's borrow rules, this prevents the
        // first marker from influencing the second decision in the same pass.
        if marks_ii_v {
            if let Some(current) = nodes[current_index].as_mut() {
                current.is_ii_v_start = true;
            }
        }
        if let Some(resolution) = resolution {
            if let Some(next) = nodes[next_index].as_mut() {
                next.is_resolution_target = true;
                next.resolution_type = Some(resolution);
            }
        }
        if let Some(relation) = dominant_relation {
            // The reading of a Blackadder leaves such a target without a mode
            // (blackadder.rs `target_mode`), and so does this one beside it.
            let mode = if next.is_sus_on_bass
                && current
                    .hybrid_candidates
                    .iter()
                    .any(|candidate| candidate.analysis.blackadder.is_some())
            {
                TonalMode::Unknown
            } else {
                next.tonal_mode
            };
            let perspective = tonal_perspective(current.tonic, next.effective_root, mode);
            let mut dominant = HarmonicClassification::with_role(HarmonicRole::Dominant);
            dominant.dominant_relation = Some(relation);
            dominant.local_degree = Some(if relation == DominantRelation::LeadingTone {
                // This is the heard root inside the local interpretation. The
                // global written degree remains on `RomanizedChord`, exposing
                // both bIII°7 notation and its vii°7/V meaning.
                Degree::new(0, RomanDegree::Vii)
            } else {
                degree_in_key(current.effective_root, next.effective_root)
            });
            dominant.perspective = Some(perspective.clone());
            match relation {
                DominantRelation::TritoneSubstitute => {
                    dominant.add_family(InterpretationFamily::TritoneSubstitute);
                }
                DominantRelation::Backdoor => {
                    dominant.add_family(InterpretationFamily::Backdoor);
                }
                DominantRelation::LeadingTone => {
                    dominant.add_family(InterpretationFamily::AppliedLeadingTone);
                }
                DominantRelation::FifthRelated => {}
            }
            if let Some(current) = nodes[current_index].as_mut() {
                let (rule_id, score, explanation) = match relation {
                    DominantRelation::FifthRelated => (
                        "builtin.ordinary.dominant_resolution",
                        1.55,
                        "Dominant-quality chord resolves by descending fifth",
                    ),
                    DominantRelation::TritoneSubstitute => (
                        "builtin.ordinary.tritone_resolution",
                        1.35,
                        "Dominant-quality chord resolves down by semitone as a tritone substitute",
                    ),
                    DominantRelation::Backdoor => (
                        "builtin.ordinary.backdoor_resolution",
                        1.4,
                        "Flat-seven dominant resolves up by whole tone to the global tonic",
                    ),
                    DominantRelation::LeadingTone => (
                        "builtin.ordinary.leading_tone_resolution",
                        1.5,
                        "Diminished collection contains the leading tone of its local target",
                    ),
                };
                push_interpretation(
                    current,
                    HarmonicInterpretation::new(rule_id, score, explanation, dominant),
                );
            }

            let mut tonic = HarmonicClassification::with_role(HarmonicRole::Tonic);
            tonic.local_degree = Some(degree_from_spelling(
                next.effective_root,
                next.effective_root,
            ));
            tonic.perspective = Some(perspective);
            if let Some(next) = nodes[next_index].as_mut() {
                push_interpretation(
                    next,
                    HarmonicInterpretation::new(
                        "builtin.ordinary.tonicized_target",
                        0.9,
                        "Chord is the realized target of a dominant relation",
                        tonic,
                    ),
                );
            }
        }
    }

    if behavior != BehaviorProfile::StrictV1 {
        return;
    }

    // StrictV1 also preserves two kinds of local-key evidence which do not
    // contain a literal V-I arrival:
    //
    // * an applied dominant may resolve deceptively to VI/bVI of its implied
    //   local key;
    // * a short pair may have a clear IV-iii, ii-iii, or iv-V reading in
    //   another key even though that key is not confirmed by a cadence.
    //
    // These are candidates, not global key changes. The lattice can therefore
    // keep the caller's key and the temporary perspective in separate k-best
    // paths instead of rewriting the displayed Roman numerals.
    detect_secondary_dominant_deceptive(nodes, next_chord);
    detect_alternate_key_sequences(nodes, next_chord);

    // A pairwise dominant relation determines the local tonic. Looking one
    // chord farther back then recognizes applied ii-V-i/I spans, including
    // the common global `IIIm7b5-VI7-IIm7` = local `iiø-V-i` reading.
    for first_index in 0..nodes.len() {
        let Some(dominant_index) = next_chord[first_index] else {
            continue;
        };
        let Some(target_index) = next_chord[dominant_index] else {
            continue;
        };
        let (Some(first), Some(dominant), Some(target)) = (
            nodes[first_index].clone(),
            nodes[dominant_index].clone(),
            nodes[target_index].clone(),
        ) else {
            continue;
        };
        if !(first.is_minor || first.is_diminished)
            || !dominant.is_dominant
            || !target.is_tonic_quality
        {
            continue;
        }
        let Some(dominant_classification) = dominant
            .harmonic_classifications
            .iter()
            .find(|classification| {
                classification.role == Some(HarmonicRole::Dominant)
                    && classification
                        .perspective
                        .as_ref()
                        .is_some_and(|perspective| {
                            perspective.local_tonic.pitch_class()
                                == target.effective_root.pitch_class()
                        })
                    && matches!(
                        classification.dominant_relation,
                        Some(DominantRelation::FifthRelated | DominantRelation::TritoneSubstitute)
                    )
            })
            .cloned()
        else {
            continue;
        };
        let Some(perspective) = dominant_classification.perspective.clone() else {
            continue;
        };
        let target_related_two =
            matches!(
                dominant_classification.dominant_relation,
                Some(DominantRelation::FifthRelated | DominantRelation::TritoneSubstitute)
            ) && semitone_distance(first.effective_root, target.effective_root) == 2;
        let tritone_substitute_related_two = dominant_classification.dominant_relation
            == Some(DominantRelation::TritoneSubstitute)
            // A related ii prepares the written substitute dominant by the
            // same descending-fifth root motion as an ordinary ii-V. In C,
            // Abm7-Db7-C is therefore bVIm7-subV7-I, not local ii-V-I.
            && semitone_distance(dominant.effective_root, first.effective_root) == 5;
        if !target_related_two && !tritone_substitute_related_two {
            continue;
        }

        let mut predominant = HarmonicClassification::with_role(HarmonicRole::Predominant);
        predominant.add_family(InterpretationFamily::AppliedCadence);
        if tritone_substitute_related_two {
            predominant.add_family(InterpretationFamily::TritoneSubstituteRelatedTwo);
        }
        predominant.local_degree =
            Some(degree_in_key(first.effective_root, perspective.local_tonic));
        predominant.perspective = Some(perspective.clone());
        if let Some(first) = nodes[first_index].as_mut() {
            first.is_ii_v_start = true;
            let (rule_id, explanation) = if tritone_substitute_related_two {
                (
                    "builtin.ordinary.tritone_substitute_related_two.predominant",
                    "Minor chord acts as the related ii of a tritone-substitute dominant",
                )
            } else {
                (
                    "builtin.ordinary.applied_two_five.predominant",
                    "Minor or half-diminished chord acts as ii of a realized local ii-V cadence",
                )
            };
            push_interpretation(
                first,
                HarmonicInterpretation::new(rule_id, 1.8, explanation, predominant),
            );
        }
        reinforce_family_for_perspective(
            nodes[dominant_index].as_mut(),
            &perspective,
            InterpretationFamily::AppliedCadence,
            "builtin.ordinary.applied_two_five.dominant",
            0.55,
            "Dominant is preceded by its related local ii chord",
        );
        reinforce_family_for_perspective(
            nodes[target_index].as_mut(),
            &perspective,
            InterpretationFamily::AppliedCadence,
            "builtin.ordinary.applied_two_five.target",
            0.35,
            "Local tonic completes a ii-V-I/i span",
        );
    }
}

fn detect_secondary_dominant_deceptive(
    nodes: &mut [Option<AnalysisNode>],
    next_chord: &[Option<usize>],
) {
    for dominant_index in 0..nodes.len() {
        let Some(target_index) = next_chord[dominant_index] else {
            continue;
        };
        let (Some(dominant), Some(target)) =
            (nodes[dominant_index].clone(), nodes[target_index].clone())
        else {
            continue;
        };
        if !dominant.is_dominant || !target.is_tonic_quality {
            continue;
        }

        // Infer the tonic normally targeted by the written dominant. E7
        // therefore implies A. A following F major is bVI in that temporary
        // A-minor frame; D7 -> Em is vi in temporary G major.
        let local_tonic = target_of_dominant(dominant.effective_root);
        if local_tonic.pitch_class() == dominant.tonic.pitch_class() {
            // The ordinary global V-vi deceptive cadence is useful too, but
            // this rule is intentionally scoped to *secondary* dominants.
            continue;
        }
        let target_distance = semitone_distance(target.effective_root, local_tonic);
        let local_mode = match (target_distance, target.quality) {
            (8, QualityClass::Major) => TonalMode::Minor,
            (9, QualityClass::Minor) => TonalMode::Major,
            _ => continue,
        };
        let perspective = tonal_perspective(dominant.tonic, local_tonic, local_mode);

        let mut dominant_classification = HarmonicClassification::with_role(HarmonicRole::Dominant);
        dominant_classification.dominant_relation = Some(DominantRelation::FifthRelated);
        dominant_classification.local_degree =
            Some(degree_in_key(dominant.effective_root, local_tonic));
        dominant_classification.add_family(InterpretationFamily::SecondaryDominantDeceptive);
        dominant_classification.perspective = Some(perspective.clone());

        let mut target_classification = HarmonicClassification::with_role(HarmonicRole::Tonic);
        target_classification.local_degree =
            Some(degree_in_key(target.effective_root, local_tonic));
        target_classification.add_family(InterpretationFamily::SecondaryDominantDeceptive);
        target_classification.perspective = Some(perspective);

        if let Some(node) = nodes[dominant_index].as_mut() {
            push_interpretation(
                node,
                HarmonicInterpretation::new(
                    "builtin.ordinary.secondary_dominant_deceptive.dominant",
                    1.45,
                    "Secondary dominant targets a local tonic but moves to its VI/bVI substitute",
                    dominant_classification,
                ),
            );
        }
        if let Some(node) = nodes[target_index].as_mut() {
            node.is_resolution_target = true;
            node.resolution_type = Some(ResolutionKind::Deceptive);
            push_interpretation(
                node,
                HarmonicInterpretation::new(
                    "builtin.ordinary.secondary_dominant_deceptive.target",
                    0.8,
                    "Chord acts as the tonic substitute in a secondary deceptive resolution",
                    target_classification,
                ),
            );
        }
    }
}

fn detect_alternate_key_sequences(
    nodes: &mut [Option<AnalysisNode>],
    next_chord: &[Option<usize>],
) {
    for first_index in 0..nodes.len() {
        let Some(second_index) = next_chord[first_index] else {
            continue;
        };
        let (Some(first), Some(second)) = (nodes[first_index].clone(), nodes[second_index].clone())
        else {
            continue;
        };
        if first.tonic.pitch_class() != second.tonic.pitch_class() {
            continue;
        }

        let root_motion = semitone_distance(second.effective_root, first.effective_root);
        let pair = if first.quality == QualityClass::Major
            && !first.is_dominant
            && second.quality == QualityClass::Minor
            && root_motion == 11
            // A minor chord of the caller's own key needs no other key:
            // Eb-Dm and Bb-Am in C are bIII-ii and bVII-vi, a borrowed chord
            // falling back into the key, not IV-iii of Bb and of F.
            && !is_diatonic_minor_of_global_key(&second)
        {
            // AbM7-Gm7 in global C is IV-iii in temporary Eb.
            Some((
                spell_pitch_class(
                    first.effective_root.letter.shift(4),
                    first.effective_root.pitch_class().offset(7),
                ),
                TonalMode::Major,
                HarmonicRole::Subdominant,
                HarmonicRole::Tonic,
                0.8,
                0.65,
                "Major IV descends by semitone to minor iii in a temporary key",
            ))
        } else if first.quality == QualityClass::Minor
            && second.quality == QualityClass::Minor
            && root_motion == 2
        {
            // Fm7-Gm7 in global C is ii-iii in temporary Eb. Dm7-Em7
            // derives global C and is excluded below as an ordinary diatonic
            // pair rather than manufacturing a duplicate perspective.
            Some((
                spell_pitch_class(
                    first.effective_root.letter.shift(6),
                    first.effective_root.pitch_class().offset(10),
                ),
                TonalMode::Major,
                HarmonicRole::Predominant,
                HarmonicRole::Tonic,
                0.55,
                0.5,
                "Two minor chords a whole tone apart form local ii-iii motion",
            ))
        } else if first.quality == QualityClass::Minor && second.is_dominant && root_motion == 2 {
            // Abm7-Bb7 in global C is iv-V in temporary Eb minor.
            Some((
                spell_pitch_class(
                    first.effective_root.letter.shift(4),
                    first.effective_root.pitch_class().offset(7),
                ),
                TonalMode::Minor,
                HarmonicRole::Subdominant,
                HarmonicRole::Dominant,
                0.8,
                0.8,
                "Minor iv rises by whole tone to V in a temporary minor key",
            ))
        } else {
            None
        };
        let Some((
            local_tonic,
            mode,
            first_role,
            second_role,
            first_score,
            second_score,
            explanation,
        )) = pair
        else {
            continue;
        };
        if local_tonic.pitch_class() == first.tonic.pitch_class() {
            continue;
        }
        let perspective = tonal_perspective(first.tonic, local_tonic, mode);

        let mut first_classification = HarmonicClassification::with_role(first_role);
        first_classification.local_degree = Some(degree_in_key(first.effective_root, local_tonic));
        first_classification.add_family(InterpretationFamily::AlternateKeySequence);
        first_classification.perspective = Some(perspective.clone());

        let mut second_classification = HarmonicClassification::with_role(second_role);
        second_classification.local_degree =
            Some(degree_in_key(second.effective_root, local_tonic));
        second_classification.add_family(InterpretationFamily::AlternateKeySequence);
        second_classification.perspective = Some(perspective);
        if second_role == HarmonicRole::Dominant {
            second_classification.dominant_relation = Some(DominantRelation::FifthRelated);
        }

        if let Some(node) = nodes[first_index].as_mut() {
            push_interpretation(
                node,
                HarmonicInterpretation::new(
                    "builtin.ordinary.alternate_key_sequence.first",
                    first_score,
                    explanation,
                    first_classification,
                ),
            );
        }
        if let Some(node) = nodes[second_index].as_mut() {
            push_interpretation(
                node,
                HarmonicInterpretation::new(
                    "builtin.ordinary.alternate_key_sequence.second",
                    second_score,
                    explanation,
                    second_classification,
                ),
            );
        }
    }
}

/// A minor triad on a degree of the caller's key: ii, iii or vi in major, i, iv
/// or v in minor.
fn is_diatonic_minor_of_global_key(node: &AnalysisNode) -> bool {
    if node.quality != QualityClass::Minor {
        return false;
    }
    let degree = semitone_distance(node.effective_root, node.tonic);
    match node.global_mode {
        TonalMode::Minor => matches!(degree, 0 | 5 | 7),
        _ => matches!(degree, 2 | 4 | 9),
    }
}

fn target_of_dominant(dominant: SpelledNote) -> SpelledNote {
    // A written dominant resolves a fourth upward: E -> A, D -> G. Spelling
    // the letter first preserves the intended applied-key name.
    spell_pitch_class(dominant.letter.shift(3), dominant.pitch_class().offset(5))
}

fn diminished_can_resolve_as_leading_tone(current: &AnalysisNode, next: &AnalysisNode) -> bool {
    if !current.is_diminished || !next.is_tonic_quality {
        return false;
    }

    let distance = semitone_distance(next.effective_root, current.effective_root);
    let is_fully_diminished_seventh = current.quality == QualityClass::Diminished
        && current.seventh == Some(SeventhQuality::Diminished);
    if is_fully_diminished_seventh {
        // The four members are separated by minor thirds. A target a semitone
        // above any member is consequently 1, 4, 7, or 10 semitones above the
        // written root.
        matches!(distance, 1 | 4 | 7 | 10)
    } else {
        distance == 1
    }
}

fn tonal_mode(chord: &ParsedChord) -> TonalMode {
    match chord.quality_parsed.class {
        QualityClass::Major => TonalMode::Major,
        QualityClass::Minor | QualityClass::Diminished | QualityClass::HalfDiminished => {
            TonalMode::Minor
        }
        QualityClass::Augmented
        | QualityClass::Suspended2
        | QualityClass::Suspended4
        | QualityClass::Power
        | QualityClass::Unknown => TonalMode::Unknown,
    }
}

fn tonal_perspective(
    global_tonic: SpelledNote,
    local_tonic: SpelledNote,
    mode: TonalMode,
) -> TonalPerspective {
    TonalPerspective {
        global_tonic,
        local_tonic,
        local_tonic_degree: degree_in_key(local_tonic, global_tonic),
        scope: if local_tonic.pitch_class() == global_tonic.pitch_class() {
            TonalScope::Global
        } else {
            TonalScope::Tonicization
        },
        mode,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ConstantStructureMember {
    kind: HybridKind,
    root: SpelledNote,
}

fn constant_structure_member(node: &AnalysisNode) -> Option<ConstantStructureMember> {
    node.hybrid_candidates.iter().find_map(|candidate| {
        let kind = candidate.analysis.kind;
        if !matches!(
            kind,
            HybridKind::SusFourNine | HybridKind::SusFourSevenFlatNine
        ) {
            return None;
        }
        Some(ConstantStructureMember {
            kind,
            root: candidate.analysis.effective_root?,
        })
    })
}

fn detect_minor_third_constant_structures(
    nodes: &mut [Option<AnalysisNode>],
    previous_chord: &[Option<usize>],
    next_chord: &[Option<usize>],
) {
    for start_index in 0..nodes.len() {
        let Some(start_node) = nodes[start_index].as_ref() else {
            continue;
        };
        let Some(first) = constant_structure_member(start_node) else {
            continue;
        };
        let Some(second_index) = next_chord[start_index] else {
            continue;
        };
        let Some(second_node) = nodes[second_index].as_ref() else {
            continue;
        };
        let Some(second) = constant_structure_member(second_node) else {
            continue;
        };
        if first.kind != second.kind || start_node.tonic != second_node.tonic {
            continue;
        }

        let step = semitone_distance(second.root, first.root);
        if !matches!(step, 3 | 9) {
            continue;
        }

        // Only the first member builds a maximal run. A later suffix would
        // otherwise receive the same contextual score more than once.
        if previous_chord[start_index]
            .and_then(|index| nodes[index].as_ref())
            .is_some_and(|previous_node| {
                previous_node.tonic == start_node.tonic
                    && constant_structure_member(previous_node).is_some_and(|previous| {
                        previous.kind == first.kind
                            && semitone_distance(first.root, previous.root) == step
                    })
            })
        {
            continue;
        }

        let tonic = start_node.tonic;
        let mut run = vec![(start_index, first), (second_index, second)];
        let mut current_index = second_index;
        let mut current = second;
        while let Some(next_index) = next_chord[current_index] {
            let Some(next_node) = nodes[next_index].as_ref() else {
                break;
            };
            let Some(next) = constant_structure_member(next_node) else {
                break;
            };
            if next.kind != first.kind
                || next_node.tonic != tonic
                || semitone_distance(next.root, current.root) != step
            {
                break;
            }
            run.push((next_index, next));
            current_index = next_index;
            current = next;
        }

        if run.len() < 3 {
            continue;
        }

        for (index, member) in run {
            let Some(node) = nodes[index].as_mut() else {
                continue;
            };
            node.constant_structure_member = Some((member.kind, member.root));
            if let Some(candidate) = node.hybrid_candidates.iter_mut().find(|candidate| {
                candidate.analysis.kind == member.kind
                    && candidate.analysis.effective_root == Some(member.root)
            }) {
                candidate.intrinsic_score += 1.0;
                candidate.evidence.push(ScoreEvidence::new(
                    "builtin.progression.constant_structure.minor_third",
                    1.0,
                    "Same-shape suspended hybrids continue a symmetric minor-third root cycle",
                ));
            }

            let mut classification = HarmonicClassification::with_role(HarmonicRole::NonFunctional);
            classification.local_degree = Some(degree_from_spelling(member.root, node.tonic));
            classification.add_source(HarmonicSource::Chromatic);
            classification.add_family(InterpretationFamily::ConstantStructure);
            classification.perspective = Some(TonalPerspective {
                global_tonic: node.tonic,
                local_tonic: node.tonic,
                local_tonic_degree: degree_from_spelling(node.tonic, node.tonic),
                scope: TonalScope::Global,
                mode: node.global_mode,
            });
            push_classification(node, classification);
        }
    }
}

fn detect_ordinary_interpretations(
    nodes: &mut [Option<AnalysisNode>],
    previous_chord: &[Option<usize>],
    next_chord: &[Option<usize>],
) {
    // Convert the context nodes to the small immutable surface consumed by
    // `ordinary`.  That pass does not need Blackadder candidates, spelling
    // preferences, or deterministic resolution flags.
    let observations: Vec<_> = nodes
        .iter()
        .map(|node| {
            node.as_ref().map(|node| HarmonyObservation {
                root: node.effective_root,
                tonic: node.tonic,
                global_mode: node.global_mode,
                quality: node.quality,
                seventh: node.seventh,
                is_dominant: node.is_dominant,
            })
        })
        .collect();

    let interpretations = infer_ordinary_interpretations(&observations, previous_chord, next_chord);
    for (node, candidates) in nodes.iter_mut().zip(interpretations) {
        let Some(node) = node.as_mut() else {
            continue;
        };
        for interpretation in candidates {
            push_interpretation(node, interpretation);
        }
    }
}

fn push_classification(node: &mut AnalysisNode, classification: HarmonicClassification) {
    if !node.harmonic_classifications.contains(&classification) {
        node.harmonic_classifications.push(classification);
    }
}

fn push_interpretation(node: &mut AnalysisNode, interpretation: HarmonicInterpretation) {
    push_classification(node, interpretation.classification.clone());
    if !node.harmonic_interpretations.iter().any(|existing| {
        existing.rule_id == interpretation.rule_id
            && existing.classification == interpretation.classification
    }) {
        node.harmonic_interpretations.push(interpretation);
    }
}

fn reinforce_family_for_perspective(
    node: Option<&mut AnalysisNode>,
    perspective: &TonalPerspective,
    family: InterpretationFamily,
    rule_id: &str,
    contribution: f64,
    explanation: &str,
) {
    let Some(node) = node else {
        return;
    };
    if let Some(classification) = node
        .harmonic_classifications
        .iter_mut()
        .find(|classification| classification.perspective.as_ref() == Some(perspective))
    {
        classification.add_family(family);
    }
    // The union above serves annotation clients.  Update the independently
    // scored state as well, otherwise the lattice would know that an applied
    // cadence exists but could not reward choosing it coherently.
    if let Some(interpretation) = node
        .harmonic_interpretations
        .iter_mut()
        .find(|interpretation| {
            interpretation.classification.perspective.as_ref() == Some(perspective)
        })
    {
        interpretation.classification.add_family(family);
        interpretation.add_evidence(rule_id, contribution, explanation);
    }
}
