//! Multi-axis interpretation of Blackadder sonorities.
//!
//! A Blackadder sonority is the pitch-class set `{0, 2, 6, 10}` measured from
//! its bass.  Those four notes do not determine one chord name or function:
//! the same sound can be heard as a dominant tension chord, a half-diminished
//! chord without its third, an augmented-seventh inversion, a whole-tone
//! fragment, or the temporary result of independent voices.
//!
//! Consequently this module never uses one large, mutually-exclusive enum.
//! Every candidate has three independent axes:
//!
//! - [`BlackadderStructure`]: which parent chord/scale explains the notes;
//! - [`BlackadderFunction`]: what the chord does in the current key/progression;
//! - [`BlackadderOrigin`]: how voice leading or orchestration produced it.
//!
//! Chord symbols can establish the pitch set and some root-motion functions.
//! Timing, voicing, and melody-dependent interpretations are emitted as weak
//! hypotheses with explicit [`BlackadderObservationKind`] requirements.  A
//! future MIDI/audio front end can satisfy those requirements without changing
//! either the public candidate schema or the k-best decoder.

use crate::analysis::{
    DominantRelation, HarmonicClassification, HarmonicRole, HarmonicSource, InterpretationFamily,
    ScoreEvidence, TonalMode, TonalPerspective, TonalScope,
};
use crate::domain::{NoteLetter, ParsedChord, PitchClass, QualityClass, SpelledNote};
use crate::profile::BehaviorProfile;
use crate::speller::{
    degree_in_key, diatonic_or_borrowed_note, name_of_pitch_class, semitone_distance,
    spell_chord_tone, spell_pitch_class, target_accidental_preference,
};
use crate::structure;

/// The conventional spelling of the tritone in the bass-rooted dominant view.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TritoneSpelling {
    SharpEleventh,
    FlatFifth,
    Ambiguous,
}

/// Pitch-class parity identifies one of the two whole-tone collections.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum WholeToneCollection {
    /// C-D-E-F#-G#-Bb and enharmonic equivalents.
    EvenPitchClasses,
    /// Db-Eb-F-G-A-B and enharmonic equivalents.
    OddPitchClasses,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
/// A chord-scale suggested by one structural reading.
pub enum BlackadderScale {
    LydianDominant,
    LocrianNaturalTwo,
    WholeTone(WholeToneCollection),
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
/// A pitch-set or parent-chord explanation, independent of harmonic function.
pub enum BlackadderStructure {
    /// The written augmented triad retained above an independent slash bass.
    AugmentedTriadOverBass,
    /// `7(9,#11)` or `7(9,b5)` with the third and fifth omitted.
    DominantNinthOmitThirdAndFifth { tritone_spelling: TritoneSpelling },
    /// `m7b5(add9)` with the minor third omitted.
    HalfDiminishedAddNineOmitThird,
    /// An `aug7` chord whose seventh is in the bass.
    AugmentedSeventhThirdInversion,
    /// An augmented-sixth spelling of the ten-semitone outer interval.
    AugmentedSixth,
    /// The four notes regarded as a fragment of a whole-tone collection.
    WholeToneSubset,
    /// Existing compatibility interpretation: a different dominant root is
    /// inferred and the written bass is that dominant's third.
    RootlessDominantThirdInBass,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
/// Progression-level role.  Several roles may compete for the same sonority.
pub enum BlackadderFunction {
    Dominant,
    SecondaryDominant,
    TritoneSubstitute,
    BackdoorDominant,
    SubdominantMinor,
    Predominant,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
/// A generative/voice-leading account, separate from chord function.
pub enum BlackadderOrigin {
    UpperStructureWithIndependentBass,
    SplitVoiceLeading,
    Incidental,
    ChordScaleSonority,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
/// Missing observations that a symbolic chord sequence cannot establish.
pub enum BlackadderObservationKind {
    VoiceLeading,
    Timing,
    MeterPosition,
    PartSeparation,
    MelodicScaleContext,
    AugmentedSixthResolution,
}

#[derive(Clone, Debug, Default, PartialEq)]
/// Normalized facts that a future MIDI/audio analyzer can provide.
///
/// These are derived observations rather than raw MIDI events.  This keeps the
/// harmony engine independent from one input format: a MIDI, MusicXML, or audio
/// adapter may all populate the same fields.
pub struct BlackadderObservations {
    pub split_voice_leading: Option<bool>,
    pub incidental_formation: Option<bool>,
    pub whole_tone_context: Option<bool>,
    pub augmented_sixth_resolution: Option<bool>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
/// One factorized Blackadder hypothesis retained by local and k-best APIs.
pub struct BlackadderInterpretation {
    /// Canonical root of the `{0,2,6,10}` representation: always the bass.
    pub canonical_bass: SpelledNote,
    /// Root written before `aug` in the caller's original slash symbol.
    ///
    /// Augmented triads are symmetric, so this is observed notation rather
    /// than a separate harmonic hypothesis.
    pub written_upper_root: SpelledNote,
    /// Deterministic display orientation of the augmented upper structure.
    ///
    /// The member a tritone above the bass is used.  For example, every
    /// rotation of `{F#, G#/Ab, C, E}` is displayed canonically as `Caug/F#`
    /// while `written_upper_root` still preserves `G#`, `E`, or `C`.
    pub canonical_upper_root: SpelledNote,
    pub structure: BlackadderStructure,
    pub function: Option<BlackadderFunction>,
    pub origin: Option<BlackadderOrigin>,
    /// Root used when measuring functional motion.  This is normally the bass,
    /// but differs for aug7 and rootless-dominant readings.
    pub effective_root: Option<SpelledNote>,
    /// The following chord root when a textual progression establishes one.
    pub target_root: Option<SpelledNote>,
    pub scale: Option<BlackadderScale>,
    /// Common multi-axis view shared with ordinary (non-Blackadder)
    /// progression analysis. `function` remains above as a compatibility
    /// projection of these more precise fields.
    pub classification: HarmonicClassification,
    /// Empty means the available input supports the candidate.  A non-empty
    /// list means the interpretation remains possible but needs richer input.
    pub unresolved_observations: Vec<BlackadderObservationKind>,
}

#[derive(Clone, Copy, Debug, Default)]
/// Optional observations and symbolic context supplied to local analysis.
pub struct BlackadderContext<'a> {
    pub tonic: Option<SpelledNote>,
    pub previous_chord: Option<&'a ParsedChord>,
    pub next_chord: Option<&'a ParsedChord>,
    pub observations: Option<&'a BlackadderObservations>,
}

#[derive(Clone, Debug)]
pub(crate) struct ScoredBlackadder {
    pub interpretation: BlackadderInterpretation,
    pub alter: String,
    pub root_override: Option<SpelledNote>,
    pub bass_preference: Option<bool>,
    pub intrinsic_score: f64,
    pub evidence: Vec<ScoreEvidence>,
}

/// Return every supported reading of an augmented-over-bass Blackadder shape.
pub(crate) fn analyze_blackadder(
    chord: &ParsedChord,
    context: BlackadderContext<'_>,
    behavior: BehaviorProfile,
) -> Vec<ScoredBlackadder> {
    let Some(bass) = chord.bass else {
        return Vec::new();
    };
    if !is_plain_augmented_triad(chord) || !has_exact_blackadder_shape(chord, bass) {
        return Vec::new();
    }
    // A Blackadder next is heard from its bass, where the chord it can be has
    // its root; its written augmented root is only the name of the triad.
    let next_blackadder = context.next_chord.and_then(blackadder_bass);
    let next_on_bass = next_blackadder.zip(context.next_chord).map(|(root, next)| {
        let mut next = next.clone();
        next.root = root;
        next
    });
    let context = BlackadderContext {
        next_chord: next_on_bass.as_ref().or(context.next_chord),
        ..context
    };

    let bass_preference = bass_preference_from_resolution(bass, context.next_chord);
    // The bass as the key names it: Eb in Ab, not the D# of a sharp default,
    // whose degree there is ##IV (Aaug/Eb, V of Ab, read as D#7(9,b5)); Bb,
    // the V/V of Ab, over Abaug/D, not A# (##I).  A note of the key, or one it
    // borrows (bIII, bVI, bVII), is named as that degree, as the chord symbol
    // is: Bb in C, not the A# of #VI7(9,b5).
    let key_bass = key_name(bass, context.tonic);
    let canonical_bass = match bass_preference {
        None => key_bass,
        Some(_) => None,
    }
    .unwrap_or_else(|| name_of_pitch_class(bass.pitch_class(), bass_preference));
    // A bass falling a semitone into the root of the chord it leads to, as the
    // root of its subV or as the approach under V+, is named on the letter
    // above that root: Cb over Bb (bII), Gb over F in I Iaug/bV IV.  A flat
    // preference alone kept B, and wrote the subV of Bb as #I7(9,b5).
    let falling_bass = falling_neighbor_name(bass, context.next_chord);
    // The written augmented root is evidence, not a separate interpretation:
    // all three rotations have the same pitch classes.  Use the member a
    // tritone above the bass as the deterministic public shape.  Key spelling
    // controls only the note name chosen for that pitch class.
    let written_upper_root = chord.root;
    let canonical_upper_root = name_of_pitch_class(
        canonical_bass.pitch_class().offset(6),
        context.tonic.and_then(target_accidental_preference),
    );
    // The aug7-in-third-inversion identity is more specific: its root must be
    // the member a major second above the bass.  Keep that theoretical root
    // separate from the canonical augmented-triad display orientation.
    // Where it resolves a fourth up, it is named as the V of that chord.
    let augmented_seventh_target = context
        .next_chord
        .filter(|next| {
            semitone_distance(next.root, canonical_bass) == 7
                && (structure::is_tonic_for(next, behavior)
                    || structure::is_dominant_for(next, behavior))
        })
        .map(|next| next.root);
    let augmented_seventh_root = augmented_seventh_target.map_or_else(
        || {
            spell_pitch_class(
                canonical_bass.letter.shift(1),
                canonical_bass.pitch_class().offset(2),
            )
        },
        |target| {
            spell_pitch_class(
                target.letter.shift(4),
                canonical_bass.pitch_class().offset(2),
            )
        },
    );
    let root_override = (chord.root != canonical_upper_root).then_some(canonical_upper_root);
    // The public label uses the contextually respelled bass. Classify the
    // tritone against that same spelling so `Eaug/A# -> Eaug/Bb` also changes
    // `b5` to the theoretically consistent `#11`.
    let tritone_spelling = classify_tritone_spelling(chord, canonical_bass, behavior);
    let whole_tone = if canonical_bass.pitch_class().value() % 2 == 0 {
        WholeToneCollection::EvenPitchClasses
    } else {
        WholeToneCollection::OddPitchClasses
    };
    let repeated_augmented_upper = repeats_augmented_upper_structure(chord, context.previous_chord);
    let mut readings = Vec::new();

    // 1. Preserve the literal upper-structure view.  This is the least
    // committal interpretation and acts as a useful fallback when no function
    // is established by the following chord.
    readings.push(scored(
        interpretation(
            canonical_bass,
            written_upper_root,
            canonical_upper_root,
            BlackadderStructure::AugmentedTriadOverBass,
            None,
            Some(BlackadderOrigin::UpperStructureWithIndependentBass),
            Some(canonical_upper_root),
            None,
            None,
            Vec::new(),
        ),
        format!("{canonical_upper_root}aug/{canonical_bass}"),
        root_override,
        bass_preference,
        if repeated_augmented_upper { 1.25 } else { 0.25 },
        "builtin.blackadder.structure.upper_augmented",
        if repeated_augmented_upper {
            "Augmented upper structure is retained from the preceding augmented chord while the bass changes"
        } else {
            "Exact {0,2,6,10} sonority written as an augmented triad over an independent bass"
        },
    ));

    // 2. In I -> Iaug/approach-bass -> IV, the augmented upper structure is
    // V+ of IV while the slash bass is an independent upper chromatic neighbor
    // of the target bass, passing down from the fifth: 5 b5 4, Gb over F, as
    // the subV reading of the same chord names it.  The bass keeps its sharp
    // name where the same notes are a chord on it that names it so
    // (F#m7-5(9) going to B7, D7(9,#11)/F# going to G or Dm7).
    if let (Some(tonic), Some(previous), Some(next)) =
        (context.tonic, context.previous_chord, context.next_chord)
    {
        let previous_establishes_tonic_upper = previous.root.pitch_class() == tonic.pitch_class()
            && canonical_upper_root.pitch_class() == tonic.pitch_class()
            && structure::is_tonic_for(previous, behavior);
        // The augmented chord itself before the bass moves: I Iaug Iaug/#IV IV.
        let previous_establishes_upper =
            previous_establishes_tonic_upper || repeated_augmented_upper;
        let upper_is_augmented_dominant = semitone_distance(next.root, canonical_upper_root) == 5
            && structure::is_tonic_for(next, behavior);
        let bass_descends_to_target = semitone_distance(next.root, bass) == 11;
        if previous_establishes_upper && upper_is_augmented_dominant && bass_descends_to_target {
            let approach_bass = falling_bass.unwrap_or(canonical_bass);
            readings.push(scored(
                interpretation(
                    approach_bass,
                    written_upper_root,
                    canonical_upper_root,
                    BlackadderStructure::AugmentedTriadOverBass,
                    Some(BlackadderFunction::SecondaryDominant),
                    Some(BlackadderOrigin::UpperStructureWithIndependentBass),
                    Some(canonical_upper_root),
                    Some(next.root),
                    None,
                    Vec::new(),
                ),
                format!("{canonical_upper_root}aug/{approach_bass}"),
                root_override,
                bass_preference,
                1.5,
                "builtin.blackadder.function.augmented_dominant_with_approach_bass",
                "Augmented upper structure functions as V+ of the target while the slash bass descends chromatically into that target",
            ));
        }
    }
    // 3. A bass-rooted dominant-tension structure is always algebraically
    // possible.  Its more specific function is inferred from root motion, but
    // the score for that motion is attached to a lattice edge, not here.
    let (dominant_function, target_root) = dominant_function_from_next(
        canonical_bass,
        context.tonic,
        context.next_chord,
        next_blackadder,
        behavior,
    );
    let tension = match tritone_spelling {
        TritoneSpelling::FlatFifth => "b5",
        TritoneSpelling::SharpEleventh | TritoneSpelling::Ambiguous => "#11",
    };
    let (dominant_bass, dominant_tritone, dominant_tension) =
        match (dominant_function, falling_bass) {
            (Some(BlackadderFunction::TritoneSubstitute), Some(root)) => (
                root,
                classify_tritone_spelling(chord, root, behavior),
                "#11",
            ),
            _ => (canonical_bass, tritone_spelling, tension),
        };
    readings.push(scored(
        interpretation(
            dominant_bass,
            written_upper_root,
            canonical_upper_root,
            BlackadderStructure::DominantNinthOmitThirdAndFifth {
                tritone_spelling: dominant_tritone,
            },
            dominant_function,
            Some(BlackadderOrigin::ChordScaleSonority),
            Some(dominant_bass),
            target_root,
            Some(BlackadderScale::LydianDominant),
            Vec::new(),
        ),
        format!("{dominant_bass}7(9,{dominant_tension})"),
        root_override,
        bass_preference,
        0.0,
        "builtin.blackadder.structure.dominant_ninth",
        "Blackadder core read as a bass-rooted dominant ninth with omitted third and fifth",
    ));

    // 4. Replacing the absent minor third yields the half-diminished reading.
    // Because the defining minor third is absent, the pitch set alone is weak
    // evidence. Assert a predominant role only for the characteristic
    // iiø(add9)-V motion: the following chord must be dominant-quality and its
    // root must lie a perfect fourth above the Blackadder bass.
    let halfdim_target = context
        .next_chord
        .filter(|next| {
            semitone_distance(next.root, canonical_bass) == 5
                && structure::is_dominant_for(next, behavior)
        })
        .map(|next| next.root);
    // Also the iiø of the relative minor going to its i without a V (Caug/F#
    // Fdim7 Em7 in G; the caller looks through the passing chord): the bass on
    // VII, and the minor vi a whole step below it.
    let relative_minor = context
        .tonic
        .zip(context.next_chord)
        .filter(|(tonic, next)| {
            semitone_distance(canonical_bass, *tonic) == 11
                && semitone_distance(next.root, *tonic) == 9
                && next.quality_parsed.class == QualityClass::Minor
        });
    let halfdim_function = (halfdim_target.is_some() || relative_minor.is_some())
        .then_some(BlackadderFunction::Predominant);
    // Its root is the root of a chord, not a note passing by: a fifth over the
    // V it goes to (F# under B7), or else as the key names it (F#m7-5(9) in C
    // even where the bass goes on down to F), never the name a semitone
    // motion gives a passing bass (Gbm7-5(9)).
    let halfdim_root = halfdim_target
        .map(|target| spell_pitch_class(target.letter.shift(4), bass.pitch_class()))
        .or(key_bass)
        .unwrap_or(canonical_bass);
    readings.push(scored(
        interpretation(
            halfdim_root,
            written_upper_root,
            canonical_upper_root,
            BlackadderStructure::HalfDiminishedAddNineOmitThird,
            halfdim_function,
            None,
            Some(halfdim_root),
            halfdim_target,
            Some(BlackadderScale::LocrianNaturalTwo),
            Vec::new(),
        ),
        format!("{halfdim_root}m7-5(9)"),
        root_override,
        bass_preference,
        if relative_minor.is_some() { 2.0 } else { 0.0 },
        "builtin.blackadder.structure.half_diminished",
        "Blackadder core permits an m7b5(add9) reading, but its minor third is omitted",
    ));

    // 5. For every Blackadder set, the note a major second over the bass can
    // be the root of aug7 and the bass can be its seventh.  Because this is a
    // mathematical identity rather than contextual evidence, its base score
    // is deliberately neutral; its resolution a fourth up (D+7/C to G) is
    // evidence on the lattice edge, as for the other dominants.
    let augmented_seventh_bass = augmented_seventh_target.map_or(canonical_bass, |_| {
        spell_chord_tone(augmented_seventh_root, 10)
    });
    let augmented_seventh_function = augmented_seventh_target.map(|target| {
        if context
            .tonic
            .is_some_and(|tonic| tonic.pitch_class() == target.pitch_class())
        {
            BlackadderFunction::Dominant
        } else {
            BlackadderFunction::SecondaryDominant
        }
    });
    readings.push(scored(
        interpretation(
            augmented_seventh_bass,
            written_upper_root,
            canonical_upper_root,
            BlackadderStructure::AugmentedSeventhThirdInversion,
            augmented_seventh_function,
            None,
            Some(augmented_seventh_root),
            augmented_seventh_target,
            None,
            Vec::new(),
        ),
        format!("{augmented_seventh_root}aug7/{augmented_seventh_bass}"),
        root_override,
        bass_preference,
        0.0,
        "builtin.blackadder.structure.aug7_inversion",
        "Blackadder core read as an augmented-seventh chord in third inversion",
    ));

    // 6. Every exact set belongs to one whole-tone collection, so membership
    // alone is weak evidence.  Melody or neighboring voicings can later turn
    // this into a strong chord-scale interpretation.
    // A Blackadder a whole tone from the one before or after it is in the
    // same collection, and the two move within it (F#@ E@ D@): that succession
    // is the whole-tone context itself, written in the chord symbols.
    let whole_tone_succession = context
        .previous_chord
        .and_then(blackadder_bass)
        .into_iter()
        .chain(next_blackadder)
        .any(|other| matches!(semitone_distance(other, bass), 2 | 10));
    let observed_whole_tone = context
        .observations
        .and_then(|observations| observations.whole_tone_context);
    let whole_tone_from_succession = observed_whole_tone.is_none() && whole_tone_succession;
    let mut whole_tone_requirements = vec![BlackadderObservationKind::MelodicScaleContext];
    let whole_tone_score = observation_score(
        observed_whole_tone.or(whole_tone_succession.then_some(true)),
        &mut whole_tone_requirements,
        BlackadderObservationKind::MelodicScaleContext,
        -0.5,
        3.0,
        -2.0,
    );
    readings.push(scored(
        interpretation(
            canonical_bass,
            written_upper_root,
            canonical_upper_root,
            BlackadderStructure::WholeToneSubset,
            None,
            Some(BlackadderOrigin::ChordScaleSonority),
            None,
            None,
            Some(BlackadderScale::WholeTone(whole_tone)),
            whole_tone_requirements,
        ),
        format!("{canonical_bass}7(9,{tension})"),
        root_override,
        bass_preference,
        whole_tone_score,
        if whole_tone_from_succession {
            "builtin.blackadder.structure.whole_tone.succession"
        } else {
            "builtin.blackadder.structure.whole_tone"
        },
        if whole_tone_from_succession {
            "A Blackadder a whole tone away moves with it in the same whole-tone collection"
        } else {
            "Blackadder core is a subset of one whole-tone collection"
        },
    ));

    // 7. SDm is key-relative rather than a local chord shape.  A pitch-class
    // match to b6 creates a candidate; exact scale-degree spelling contributes
    // a small extra amount because it is stronger evidence than enharmonic
    // equivalence alone.  Holding b6 is not yet a function: the candidate
    // needs the Blackadder's own place in the SDm family, on bVII (IVmM7 over
    // bVII, Bb C E Ab in C), or a move SDm makes, to I, to V, or to iii.
    if let Some(tonic) = context.tonic {
        if blackadder_pitch_classes(canonical_bass).contains(&tonic.pitch_class().offset(8))
            && (semitone_distance(bass, tonic) == 10
                || context.next_chord.is_some_and(|next| {
                    subdominant_minor_goes_to(next, tonic)
                        // a Blackadder is not the I or iii, but on V it is V
                        && next_blackadder
                            .is_none_or(|next_bass| semitone_distance(next_bass, tonic) == 7)
                }))
        {
            let target = context
                .next_chord
                .filter(|next| {
                    next_blackadder.is_none() && next.root.pitch_class() == tonic.pitch_class()
                })
                .map(|next| next.root);
            let exact_flat_six = contains_spelled_flat_six(chord, bass, tonic, behavior);
            let score = if exact_flat_six { 1.0 } else { 0.35 };
            // SDm is borrowed from the parallel minor, and its notes are the
            // key's: bVII, not the #VI a rising bass would give it.
            let sdm_bass = key_bass.unwrap_or(canonical_bass);
            let sdm_tension = match classify_tritone_spelling(chord, sdm_bass, behavior) {
                TritoneSpelling::FlatFifth => "b5",
                TritoneSpelling::SharpEleventh | TritoneSpelling::Ambiguous => "#11",
            };
            readings.push(scored(
                interpretation(
                    sdm_bass,
                    written_upper_root,
                    canonical_upper_root,
                    BlackadderStructure::AugmentedTriadOverBass,
                    Some(BlackadderFunction::SubdominantMinor),
                    Some(BlackadderOrigin::ChordScaleSonority),
                    Some(sdm_bass),
                    target,
                    None,
                    Vec::new(),
                ),
                format!("{sdm_bass}7(9,{sdm_tension})"),
                root_override,
                bass_preference,
                score,
                if exact_flat_six {
                    "builtin.blackadder.function.sdm.spelled_flat_six"
                } else {
                    "builtin.blackadder.function.sdm.enharmonic_flat_six"
                },
                "The sonority contains the current key's flat-six scale degree and supports an SDm reading",
            ));
        }
    }

    // 8. An augmented-sixth interpretation requires the ten-semitone member
    // to be written as a diatonic sixth above the bass.  Resolution behavior is
    // intentionally deferred to MIDI/voice-leading observations.
    if contains_spelled_augmented_sixth(chord, bass, behavior) {
        let mut requirements = vec![BlackadderObservationKind::AugmentedSixthResolution];
        let score = observation_score(
            context
                .observations
                .and_then(|observations| observations.augmented_sixth_resolution),
            &mut requirements,
            BlackadderObservationKind::AugmentedSixthResolution,
            0.0,
            3.5,
            -2.0,
        );
        readings.push(scored(
            interpretation(
                canonical_bass,
                written_upper_root,
                canonical_upper_root,
                BlackadderStructure::AugmentedSixth,
                Some(BlackadderFunction::Predominant),
                None,
                Some(canonical_bass),
                context.next_chord.map(|next| next.root),
                None,
                requirements,
            ),
            format!("{canonical_bass}(+6,9,#11)"),
            root_override,
            bass_preference,
            score,
            "builtin.blackadder.structure.augmented_sixth",
            "The ten-semitone member is spelled as an augmented sixth above the bass",
        ));
    }

    // 9/10. Text alone cannot distinguish independent voice leading from an
    // incidental verticality.  Keep both hypotheses at low rank and expose
    // exactly which observations would allow a future MIDI analyzer to decide.
    let split_flag = context
        .observations
        .and_then(|observations| observations.split_voice_leading);
    let mut split_requirements = vec![BlackadderObservationKind::VoiceLeading];
    let mut split_score = observation_score(
        split_flag,
        &mut split_requirements,
        BlackadderObservationKind::VoiceLeading,
        -1.0,
        4.0,
        -3.0,
    );
    if repeated_augmented_upper && split_flag.is_none() {
        // Caug -> Caug/F# is concrete symbolic evidence that the augmented
        // upper voices may have been retained while only the bass moved. It
        // cannot prove the actual voicing, but it should lift the linear
        // account above generic unresolved fallbacks.
        split_score = 3.0;
    }
    readings.push(scored(
        interpretation(
            canonical_bass,
            written_upper_root,
            canonical_upper_root,
            BlackadderStructure::AugmentedTriadOverBass,
            None,
            Some(BlackadderOrigin::SplitVoiceLeading),
            Some(canonical_upper_root),
            None,
            None,
            split_requirements,
        ),
        format!("{canonical_upper_root}aug/{canonical_bass}"),
        root_override,
        bass_preference,
        split_score,
        "builtin.blackadder.origin.split_voice_leading",
        "Upper structure and bass may be independent melodic lines",
    ));

    let incidental_flag = context
        .observations
        .and_then(|observations| observations.incidental_formation);
    let mut incidental_requirements = vec![
        BlackadderObservationKind::Timing,
        BlackadderObservationKind::MeterPosition,
        BlackadderObservationKind::PartSeparation,
    ];
    let incidental_score = match incidental_flag {
        Some(true) => {
            incidental_requirements.clear();
            4.0
        }
        Some(false) => {
            incidental_requirements.clear();
            -3.5
        }
        None => -1.5,
    };
    readings.push(scored(
        interpretation(
            canonical_bass,
            written_upper_root,
            canonical_upper_root,
            BlackadderStructure::AugmentedTriadOverBass,
            None,
            Some(BlackadderOrigin::Incidental),
            None,
            None,
            None,
            incidental_requirements,
        ),
        format!("{canonical_upper_root}aug/{canonical_bass}"),
        root_override,
        bass_preference,
        incidental_score,
        "builtin.blackadder.origin.incidental",
        "A short weak-beat sonority assembled across parts may be incidental",
    ));

    // 11. Preserve the pre-existing rootless dominant interpretation as an
    // additional candidate, but never let it replace the canonical bass-rooted
    // Blackadder analyses.  It is generated only when its inferred root really
    // resolves to the following tonic-like chord.  Its bass is that
    // dominant's third and named so (F# of D7), whatever the bass's own motion.
    if let Some(next) = context.next_chord {
        // The root a major third below the bass, named as the V of the chord
        // it resolves to (Bb over Abaug/D before Eb): naming it from the
        // bass's preference took the bass's upward resolution (D to Eb) for
        // its own and wrote A#.
        let dominant_pc = canonical_bass.pitch_class().offset(8);
        let dominant = spell_pitch_class(next.root.letter.shift(4), dominant_pc);
        let distance = semitone_distance(next.root, dominant);
        let target_supports_dominant_motion =
            structure::is_tonic_for(next, behavior) || structure::is_dominant_for(next, behavior);
        if distance == 5 && target_supports_dominant_motion {
            let third = spell_chord_tone(dominant, 4);
            readings.push(scored(
                interpretation(
                    third,
                    written_upper_root,
                    canonical_upper_root,
                    BlackadderStructure::RootlessDominantThirdInBass,
                    Some(BlackadderFunction::SecondaryDominant),
                    None,
                    Some(dominant),
                    Some(next.root),
                    Some(BlackadderScale::LydianDominant),
                    Vec::new(),
                ),
                format!("{dominant}7(9,#11)/{third}"),
                root_override,
                bass_preference,
                0.0,
                "builtin.blackadder.structure.rootless_dominant_third_in_bass",
                "The same notes support a rootless dominant whose third is the written bass",
            ));
        }
    }

    // 12. V/V over its third before the ii of the same root (Caug/F# Dm7 in C,
    // D7(9,#11)/F#): the ii comes between it and the V it leads to.
    if let (Some(tonic), Some(next)) = (context.tonic, context.next_chord) {
        // not where the augmented triad is only retained (see below)
        if !repeated_augmented_upper
            && semitone_distance(canonical_bass, tonic) == 6
            && semitone_distance(next.root, tonic) == 2
            && next.quality_parsed.class == QualityClass::Minor
        {
            let dominant = spell_pitch_class(tonic.letter.shift(1), tonic.pitch_class().offset(2));
            let target = spell_pitch_class(tonic.letter.shift(4), tonic.pitch_class().offset(7));
            let third = spell_chord_tone(dominant, 4);
            readings.push(scored(
                interpretation(
                    third,
                    written_upper_root,
                    canonical_upper_root,
                    BlackadderStructure::RootlessDominantThirdInBass,
                    Some(BlackadderFunction::SecondaryDominant),
                    None,
                    Some(dominant),
                    Some(target),
                    Some(BlackadderScale::LydianDominant),
                    Vec::new(),
                ),
                format!("{dominant}7(9,#11)/{third}"),
                root_override,
                bass_preference,
                0.0,
                "builtin.blackadder.structure.rootless_dominant_before_supertonic",
                "The same notes support V/V over its third, whose V follows the supertonic of the same root",
            ));
        }
    }

    // 13. Beside the iiø of the relative minor, the key's own V over its third
    // (D7(9,#11)/F# to Em7 in G), heard as deceptive: the notes are the same.
    if let Some((tonic, _)) = relative_minor {
        let dominant = spell_pitch_class(tonic.letter.shift(4), tonic.pitch_class().offset(7));
        let third = spell_chord_tone(dominant, 4);
        readings.push(scored(
            interpretation(
                third,
                written_upper_root,
                canonical_upper_root,
                BlackadderStructure::RootlessDominantThirdInBass,
                Some(BlackadderFunction::Dominant),
                None,
                Some(dominant),
                Some(tonic),
                Some(BlackadderScale::LydianDominant),
                Vec::new(),
            ),
            format!("{dominant}7(9,#11)/{third}"),
            root_override,
            bass_preference,
            1.0,
            "builtin.blackadder.structure.rootless_dominant_deceptive",
            "The same notes support the key's dominant over its third, moving deceptively to vi",
        ));
    }

    // 14. Where nothing above settles a dominant over its third, the notes
    // still make one (Caug/F#: D7(9,#11)/F#, its seventh, ninth and #11 over
    // the third): kept low, beside the half-diminished chord on the bass.
    if !readings.iter().any(|reading| {
        reading.interpretation.structure == BlackadderStructure::RootlessDominantThirdInBass
    }) {
        let third = key_bass.unwrap_or(canonical_bass);
        let dominant = spell_pitch_class(third.letter.shift(5), third.pitch_class().offset(8));
        readings.push(scored(
            interpretation(
                third,
                written_upper_root,
                canonical_upper_root,
                BlackadderStructure::RootlessDominantThirdInBass,
                None,
                None,
                Some(dominant),
                None,
                Some(BlackadderScale::LydianDominant),
                Vec::new(),
            ),
            format!("{dominant}7(9,#11)/{third}"),
            root_override,
            bass_preference,
            -0.25,
            "builtin.blackadder.structure.rootless_dominant_unresolved",
            "The same notes make a dominant over its third, though nothing here resolves it",
        ));
    }

    classify_readings(&mut readings, context);
    if repeated_augmented_upper {
        for reading in &mut readings {
            // A dominant heard in the retained triad itself is not inferred
            // from the bass.
            if matches!(
                reading.interpretation.structure,
                BlackadderStructure::AugmentedTriadOverBass
                    | BlackadderStructure::AugmentedSeventhThirdInversion
            ) {
                continue;
            }
            if matches!(
                reading.interpretation.function,
                Some(
                    BlackadderFunction::Dominant
                        | BlackadderFunction::SecondaryDominant
                        | BlackadderFunction::TritoneSubstitute
                        | BlackadderFunction::BackdoorDominant
                )
            ) {
                // The functional reading remains available, but callers can
                // see that chord symbols alone do not settle whether the bass
                // or the retained augmented upper structure governs hearing.
                reading
                    .interpretation
                    .classification
                    .add_family(InterpretationFamily::VoiceLeadingRequired);
            }
        }
    }

    // A negative prior must not turn an observation-dependent explanation
    // into a practical impossibility.  When chord-symbol context establishes
    // no conventional function at all, let the three unresolved fallback
    // families rise just above unsupported neutral labels.  Their scores stay
    // tiny: this changes relative rank, not confidence.  Positive/negative
    // MIDI observations and any supported functional reading bypass this
    // fallback and retain their ordinary weights.
    rank_unresolved_fallbacks(&mut readings);

    readings
}

/// The name of a bass under an augmented triad that is not a Blackadder,
/// from where it moves and the key.
///
/// A bass a semitone from the chord it moves to is named from that chord's
/// root: the step above it when it falls, the step below when it rises (D
/// under Eb).  Otherwise it is named as the key names its notes, a note the
/// key has or borrows as that degree, and a semitone over the tonic as its
/// bII.
pub(crate) fn named_bass(bass: SpelledNote, context: BlackadderContext<'_>) -> SpelledNote {
    let bass_preference = bass_preference_from_resolution(bass, context.next_chord);
    match (bass_preference, context.next_chord, context.tonic) {
        (Some(rises), Some(next), _) => spell_pitch_class(
            next.root.letter.shift(if rises { 6 } else { 1 }),
            bass.pitch_class(),
        ),
        (None, _, Some(tonic)) => diatonic_or_borrowed_note(bass, tonic).unwrap_or_else(|| {
            if semitone_distance(bass, tonic) == 1 {
                spell_pitch_class(tonic.letter.shift(1), bass.pitch_class())
            } else {
                name_of_pitch_class(bass.pitch_class(), target_accidental_preference(tonic))
            }
        }),
        _ => name_of_pitch_class(bass.pitch_class(), bass_preference),
    }
}

/// Candidate-specific transition evidence used by both 1-best metadata and the
/// k-best lattice.  Keeping it here prevents display code from reimplementing
/// music-theory conditions.
pub(crate) fn transition_evidence(
    interpretation: &BlackadderInterpretation,
    next: &ParsedChord,
    tonic: SpelledNote,
    behavior: BehaviorProfile,
) -> Vec<ScoreEvidence> {
    // another Blackadder is heard from its bass, as in `analyze_blackadder`
    let next_blackadder = blackadder_bass(next);
    let next_on_bass = next_blackadder.map(|root| {
        let mut next = next.clone();
        next.root = root;
        next
    });
    let next = next_on_bass.as_ref().unwrap_or(next);
    let same_root = interpretation
        .effective_root
        .is_some_and(|root| root.pitch_class() == next.root.pitch_class());
    // A dominant on the bass moves to the minor chord of its own root, the ii
    // of the chord it leads to (B7(9,#11) Bm7 E7 A).
    if matches!(
        interpretation.structure,
        BlackadderStructure::DominantNinthOmitThirdAndFifth { .. }
    ) && interpretation.function.is_some()
        && same_root
        && next.quality_parsed.class == QualityClass::Minor
    {
        return vec![ScoreEvidence::new(
            "builtin.blackadder.transition.dominant_before_its_minor",
            6.0,
            "Dominant moves to the minor chord of its own root, the ii of the chord it leads to",
        )];
    }
    // Held into the plain chord of the same root, the Blackadder is that chord
    // with tensions that resolve: the #11 of a dominant to its fifth
    // (D7(9,#11) D7), the ninth of a half-diminished chord up to its minor
    // third (F#m7-5(9) F#m7-5), as a suspension resolves on the same bass.
    if same_root
        && interpretation.function.is_none()
        && match interpretation.structure {
            BlackadderStructure::DominantNinthOmitThirdAndFifth { .. } => {
                structure::is_dominant_for(next, behavior)
            }
            BlackadderStructure::HalfDiminishedAddNineOmitThird => {
                next.quality_parsed.class == QualityClass::HalfDiminished
            }
            _ => false,
        }
    {
        return vec![ScoreEvidence::new(
            "builtin.blackadder.transition.same_root_resolution",
            0.8,
            "Tensions over the bass resolve into the plain chord of the same root",
        )];
    }

    // V/V moves to the ii of its own root on the way to V (not the reading
    // kept without a function, which nothing here was found to resolve).
    if interpretation.structure == BlackadderStructure::RootlessDominantThirdInBass
        && interpretation.function.is_some()
        && next.quality_parsed.class == QualityClass::Minor
        && interpretation
            .effective_root
            .is_some_and(|root| root.pitch_class() == next.root.pitch_class())
        && interpretation.target_root.is_none_or(|target| {
            next.bass
                .is_none_or(|bass| bass.pitch_class() != target.pitch_class())
        })
    {
        return vec![ScoreEvidence::new(
            "builtin.blackadder.transition.dominant_before_supertonic",
            6.0,
            "Secondary dominant of V moves to the supertonic of the same root",
        )];
    }

    if interpretation
        .target_root
        .is_some_and(|target| target.pitch_class() != next.root.pitch_class())
    {
        return Vec::new();
    }

    let (rule_id, score, explanation) = match interpretation.function {
        Some(BlackadderFunction::Predominant)
            if interpretation.structure == BlackadderStructure::AugmentedSixth
                && semitone_distance(next.root, interpretation.canonical_bass) == 11
                && structure::is_tonic_for(next, behavior) =>
        {
            (
                "builtin.blackadder.transition.augmented_sixth",
                5.7,
                "Spelled augmented-sixth outer notes converge by semitone on the following harmony",
            )
        }
        Some(BlackadderFunction::SecondaryDominant)
            if interpretation.structure == BlackadderStructure::AugmentedTriadOverBass
                && interpretation.origin
                    == Some(BlackadderOrigin::UpperStructureWithIndependentBass)
                && interpretation
                    .effective_root
                    .is_some_and(|root| semitone_distance(next.root, root) == 5)
                && semitone_distance(next.root, interpretation.canonical_bass) == 11
                && structure::is_tonic_for(next, behavior) =>
        {
            (
                "builtin.blackadder.transition.augmented_dominant_approach_bass",
                7.0,
                "Augmented dominant upper structure resolves to its target while the independent bass descends by semitone",
            )
        }
        Some(BlackadderFunction::TritoneSubstitute)
            if semitone_distance(next.root, interpretation.canonical_bass) == 11
                && (structure::is_tonic_for(next, behavior)
                    || structure::is_dominant_for(next, behavior)
                    || (next_blackadder.is_some()
                        && matches!(
                            interpretation.structure,
                            BlackadderStructure::DominantNinthOmitThirdAndFifth { .. }
                        ))) =>
        {
            (
                "builtin.blackadder.transition.tritone_substitute",
                6.0,
                "Bass-rooted altered dominant resolves to a target one semitone below",
            )
        }
        Some(BlackadderFunction::Dominant | BlackadderFunction::SecondaryDominant)
            if interpretation
                .effective_root
                .is_some_and(|root| semitone_distance(next.root, root) == 5)
                && (structure::is_tonic_for(next, behavior)
                    || (next_blackadder.is_some()
                        && matches!(
                            interpretation.structure,
                            BlackadderStructure::DominantNinthOmitThirdAndFifth { .. }
                        ))
                    || (matches!(
                        interpretation.structure,
                        BlackadderStructure::RootlessDominantThirdInBass
                            | BlackadderStructure::AugmentedSeventhThirdInversion
                    ) && structure::is_dominant_for(next, behavior))) =>
        {
            (
                "builtin.blackadder.transition.dominant",
                6.0,
                "Dominant interpretation moves upward by perfect fourth to its target",
            )
        }
        Some(BlackadderFunction::BackdoorDominant)
            if semitone_distance(next.root, interpretation.canonical_bass) == 2
                && structure::is_tonic_for(next, behavior) =>
        {
            (
                "builtin.blackadder.transition.backdoor",
                5.0,
                "Backdoor dominant interpretation resolves upward by whole tone",
            )
        }
        Some(BlackadderFunction::Predominant)
            if interpretation.structure == BlackadderStructure::HalfDiminishedAddNineOmitThird
                && semitone_distance(next.root, interpretation.canonical_bass) == 5
                && structure::is_dominant_for(next, behavior) =>
        {
            (
                "builtin.blackadder.transition.halfdim_to_dominant",
                5.5,
                "Half-diminished interpretation moves up a perfect fourth to a dominant chord",
            )
        }
        Some(BlackadderFunction::SubdominantMinor)
            if next_blackadder.is_none() && next.root.pitch_class() == tonic.pitch_class() =>
        {
            (
                "builtin.blackadder.transition.sdm_to_tonic",
                4.5,
                "Subdominant-minor interpretation resolves to the current tonic",
            )
        }
        _ => return Vec::new(),
    };
    vec![ScoreEvidence::new(rule_id, score, explanation)]
}

pub(crate) fn transition_score(
    interpretation: &BlackadderInterpretation,
    next: Option<&ParsedChord>,
    tonic: Option<SpelledNote>,
    behavior: BehaviorProfile,
) -> f64 {
    let Some(next) = next else {
        return 0.0;
    };
    transition_evidence(
        interpretation,
        next,
        tonic.unwrap_or(interpretation.canonical_bass),
        behavior,
    )
    .into_iter()
    .map(|evidence| evidence.contribution)
    .sum()
}

/// The augmented triad alone, nothing added to it or left out of it: only
/// then are its three notes and the bass the whole chord (Caug7/D has C, D,
/// E, G# and Bb, Caug(addb9)/D a Db, Caug(no3)/D no E).
pub(crate) fn is_plain_augmented_triad(chord: &ParsedChord) -> bool {
    let quality = &chord.quality_parsed;
    quality.class == QualityClass::Augmented
        && quality.seventh.is_none()
        && quality.modifiers.is_empty()
        && quality.omissions.is_empty()
        && quality.unknown_tokens.is_empty()
}

/// The bass of a Blackadder, the root of the dominant it can be.
pub(crate) fn blackadder_bass(chord: &ParsedChord) -> Option<SpelledNote> {
    if !is_plain_augmented_triad(chord) {
        return None;
    }
    chord
        .bass
        .filter(|bass| has_exact_blackadder_shape(chord, *bass))
}

pub(crate) fn has_exact_blackadder_shape(chord: &ParsedChord, bass: SpelledNote) -> bool {
    let relative: std::collections::HashSet<u8> = structure::aug_triad_pitch_classes(chord.root)
        .into_iter()
        .map(|pitch| pitch.distance_from(bass.pitch_class()))
        .collect();
    relative == std::collections::HashSet::from([2, 6, 10])
}

fn repeats_augmented_upper_structure(
    chord: &ParsedChord,
    previous_chord: Option<&ParsedChord>,
) -> bool {
    let Some(previous) = previous_chord else {
        return false;
    };
    if previous.quality_parsed.class != QualityClass::Augmented {
        return false;
    }
    structure::aug_triad_pitch_classes(previous.root)
        == structure::aug_triad_pitch_classes(chord.root)
}

/// Where subdominant minor goes: to the tonic, to the dominant (on its root or
/// over its bass, IIm7/V), or to the iii that stands for the tonic.
fn subdominant_minor_goes_to(next: &ParsedChord, tonic: SpelledNote) -> bool {
    let root = semitone_distance(next.root, tonic);
    root == 0
        || root == 7
        || next
            .bass
            .is_some_and(|bass| semitone_distance(bass, tonic) == 7)
        || (root == 4 && next.quality_parsed.class == QualityClass::Minor)
}

fn blackadder_pitch_classes(bass: SpelledNote) -> [PitchClass; 4] {
    let root = bass.pitch_class();
    [root, root.offset(2), root.offset(6), root.offset(10)]
}

fn dominant_function_from_next(
    bass: SpelledNote,
    tonic: Option<SpelledNote>,
    next: Option<&ParsedChord>,
    next_blackadder: Option<SpelledNote>,
    behavior: BehaviorProfile,
) -> (Option<BlackadderFunction>, Option<SpelledNote>) {
    let Some(next) = next else {
        return (None, None);
    };
    // Another Blackadder is a dominant on its own bass: one a fourth above is
    // the next link of a chain of dominants (F@ Bb@ Eb@), and is named as the
    // fourth of this one (Ab7 to Db, though Gaug/C# is written); one a
    // semitone below is the dominant this one is the subV of (Ab@ G@), as a
    // subV goes to a dominant (Db7 G7).
    if let Some(next_bass) = next_blackadder {
        match semitone_distance(next_bass, bass) {
            5 => {}
            11 => return (Some(BlackadderFunction::TritoneSubstitute), Some(next_bass)),
            _ => return (None, None),
        }
        let target = spell_pitch_class(bass.letter.shift(3), next_bass.pitch_class());
        let function = if tonic.is_some_and(|tonic| tonic.pitch_class() == target.pitch_class()) {
            BlackadderFunction::Dominant
        } else {
            BlackadderFunction::SecondaryDominant
        };
        return (Some(function), Some(target));
    }
    let distance = semitone_distance(next.root, bass);
    let function = match distance {
        // Of a dominant too (Gaug/Db C7 FM7), as the rootless reading allows.
        11 if structure::is_tonic_for(next, behavior)
            || structure::is_dominant_for(next, behavior) =>
        {
            Some(BlackadderFunction::TritoneSubstitute)
        }
        5 if structure::is_tonic_for(next, behavior) => {
            if tonic.is_some_and(|tonic| tonic.pitch_class() == next.root.pitch_class()) {
                Some(BlackadderFunction::Dominant)
            } else {
                Some(BlackadderFunction::SecondaryDominant)
            }
        }
        2 if structure::is_tonic_for(next, behavior) => Some(BlackadderFunction::BackdoorDominant),
        // Into the minor chord of its own root (II7 IIm7 V7), that chord the ii
        // of the one a fourth above, which this dominant leads to through it.
        0 if next.quality_parsed.class == QualityClass::Minor => {
            let target = spell_pitch_class(bass.letter.shift(3), bass.pitch_class().offset(5));
            let function = if tonic.is_some_and(|tonic| tonic.pitch_class() == target.pitch_class())
            {
                BlackadderFunction::Dominant
            } else {
                BlackadderFunction::SecondaryDominant
            };
            return (Some(function), Some(target));
        }
        _ => None,
    };
    (function, function.map(|_| next.root))
}

fn classify_tritone_spelling(
    chord: &ParsedChord,
    bass: SpelledNote,
    behavior: BehaviorProfile,
) -> TritoneSpelling {
    let Some(note) = spelled_upper_tones(chord, behavior)
        .into_iter()
        .find(|note| semitone_distance(*note, bass) == 6)
    else {
        return TritoneSpelling::Ambiguous;
    };
    match diatonic_distance(note.letter, bass.letter) {
        3 => TritoneSpelling::SharpEleventh,
        4 => TritoneSpelling::FlatFifth,
        _ => TritoneSpelling::Ambiguous,
    }
}

fn contains_spelled_augmented_sixth(
    chord: &ParsedChord,
    bass: SpelledNote,
    behavior: BehaviorProfile,
) -> bool {
    spelled_upper_tones(chord, behavior)
        .into_iter()
        .any(|note| {
            semitone_distance(note, bass) == 10 && diatonic_distance(note.letter, bass.letter) == 5
        })
}

fn contains_spelled_flat_six(
    chord: &ParsedChord,
    bass: SpelledNote,
    tonic: SpelledNote,
    behavior: BehaviorProfile,
) -> bool {
    let flat_six_pc = tonic.pitch_class().offset(8);
    let flat_six_letter = tonic.letter.shift(5);
    std::iter::once(bass)
        .chain(spelled_upper_tones(chord, behavior))
        .any(|note| note.pitch_class() == flat_six_pc && note.letter == flat_six_letter)
}

fn spelled_upper_tones(chord: &ParsedChord, behavior: BehaviorProfile) -> Vec<SpelledNote> {
    structure::spelled_tones_for(chord, chord.root, behavior)
        .into_values()
        .collect()
}

fn diatonic_distance(note: NoteLetter, reference: NoteLetter) -> usize {
    (note.index() + NoteLetter::ALL.len() - reference.index()) % NoteLetter::ALL.len()
}

/// A note as the key names it: the degree it is or borrows (bIII, bVI, bVII),
/// else on the side the key's own accidentals are.
fn key_name(note: SpelledNote, tonic: Option<SpelledNote>) -> Option<SpelledNote> {
    let tonic = tonic?;
    Some(diatonic_or_borrowed_note(note, tonic).unwrap_or_else(|| {
        name_of_pitch_class(note.pitch_class(), target_accidental_preference(tonic))
    }))
}

/// A bass a semitone over the next root, named on the letter above it (Cb
/// falling to Bb), as the root of a subV or a chromatic upper neighbor is.
fn falling_neighbor_name(
    bass: SpelledNote,
    next_chord: Option<&ParsedChord>,
) -> Option<SpelledNote> {
    let next = next_chord?;
    (semitone_distance(next.root, bass) == 11)
        .then(|| spell_pitch_class(next.root.letter.shift(1), bass.pitch_class()))
}

pub(crate) fn bass_preference_from_resolution(
    bass: SpelledNote,
    next_chord: Option<&ParsedChord>,
) -> Option<bool> {
    match semitone_distance(next_chord?.root, bass) {
        1 => Some(true),
        11 => Some(false),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn interpretation(
    canonical_bass: SpelledNote,
    written_upper_root: SpelledNote,
    canonical_upper_root: SpelledNote,
    structure: BlackadderStructure,
    function: Option<BlackadderFunction>,
    origin: Option<BlackadderOrigin>,
    effective_root: Option<SpelledNote>,
    target_root: Option<SpelledNote>,
    scale: Option<BlackadderScale>,
    unresolved_observations: Vec<BlackadderObservationKind>,
) -> BlackadderInterpretation {
    BlackadderInterpretation {
        canonical_bass,
        written_upper_root,
        canonical_upper_root,
        structure,
        function,
        origin,
        effective_root,
        target_root,
        scale,
        classification: HarmonicClassification::default(),
        unresolved_observations,
    }
}

fn classify_readings(readings: &mut [ScoredBlackadder], context: BlackadderContext<'_>) {
    for reading in readings {
        let interpretation = &mut reading.interpretation;
        let mut classification = match interpretation.function {
            Some(
                BlackadderFunction::Dominant
                | BlackadderFunction::SecondaryDominant
                | BlackadderFunction::TritoneSubstitute
                | BlackadderFunction::BackdoorDominant,
            ) => HarmonicClassification::with_role(HarmonicRole::Dominant),
            Some(BlackadderFunction::Predominant) => {
                HarmonicClassification::with_role(HarmonicRole::Predominant)
            }
            Some(BlackadderFunction::SubdominantMinor) => {
                HarmonicClassification::with_role(HarmonicRole::Subdominant)
            }
            None if matches!(
                interpretation.origin,
                Some(BlackadderOrigin::SplitVoiceLeading | BlackadderOrigin::Incidental)
            ) || interpretation.structure == BlackadderStructure::WholeToneSubset =>
            {
                HarmonicClassification::with_role(HarmonicRole::NonFunctional)
            }
            None => HarmonicClassification::default(),
        };

        match interpretation.function {
            Some(BlackadderFunction::Dominant | BlackadderFunction::SecondaryDominant) => {
                classification.dominant_relation = Some(DominantRelation::FifthRelated);
            }
            Some(BlackadderFunction::TritoneSubstitute) => {
                classification.dominant_relation = Some(DominantRelation::TritoneSubstitute);
                classification.add_family(InterpretationFamily::TritoneSubstitute);
            }
            Some(BlackadderFunction::BackdoorDominant) => {
                classification.dominant_relation = Some(DominantRelation::Backdoor);
                classification.add_family(InterpretationFamily::Backdoor);
                // Backdoor motion and SDm borrowing answer different
                // questions. When the same pitch set contains the current
                // key's flat sixth, retain both facts on one candidate while
                // still keeping the alternative SDm-role candidate.
                if context.tonic.is_some_and(|tonic| {
                    blackadder_pitch_classes(interpretation.canonical_bass)
                        .contains(&tonic.pitch_class().offset(8))
                }) {
                    classification.add_source(HarmonicSource::SubdominantMinor);
                    classification.add_family(InterpretationFamily::SubdominantMinor);
                }
            }
            Some(BlackadderFunction::SubdominantMinor) => {
                classification.add_source(HarmonicSource::SubdominantMinor);
                classification.add_family(InterpretationFamily::SubdominantMinor);
            }
            Some(BlackadderFunction::Predominant) | None => {}
        }

        if interpretation.structure == BlackadderStructure::AugmentedTriadOverBass
            && interpretation.function == Some(BlackadderFunction::SecondaryDominant)
            && interpretation.origin == Some(BlackadderOrigin::UpperStructureWithIndependentBass)
            && interpretation.target_root.is_some_and(|target| {
                semitone_distance(target, interpretation.canonical_bass) == 11
            })
        {
            classification.add_source(HarmonicSource::Chromatic);
            classification.add_family(InterpretationFamily::ChromaticApproachBass);
            classification.add_family(InterpretationFamily::SplitVoiceLeading);
        }
        match interpretation.scale {
            Some(BlackadderScale::LydianDominant) => {
                classification.add_source(HarmonicSource::LydianDominant);
            }
            Some(BlackadderScale::LocrianNaturalTwo) => {
                classification.add_source(HarmonicSource::LocrianNaturalTwo);
            }
            Some(BlackadderScale::WholeTone(_)) => {
                classification.add_source(HarmonicSource::WholeTone);
                classification.add_family(InterpretationFamily::WholeTone);
            }
            None => {}
        }
        if interpretation.structure == BlackadderStructure::AugmentedSixth {
            classification.add_family(InterpretationFamily::AugmentedSixth);
        }
        match interpretation.origin {
            Some(BlackadderOrigin::SplitVoiceLeading) => {
                classification.add_family(InterpretationFamily::SplitVoiceLeading);
            }
            Some(BlackadderOrigin::Incidental) => {
                classification.add_family(InterpretationFamily::Incidental);
            }
            Some(
                BlackadderOrigin::UpperStructureWithIndependentBass
                | BlackadderOrigin::ChordScaleSonority,
            )
            | None => {}
        }

        // Dominants are heard from the key of the chord they target. Other
        // key-relative roles (SDm and predominant) use the caller's current
        // tonic because their immediate target may be V rather than I.
        if let Some(global_tonic) = context.tonic {
            let local_tonic = match classification.role {
                Some(HarmonicRole::Dominant) => interpretation.target_root,
                Some(HarmonicRole::Predominant | HarmonicRole::Subdominant) => Some(global_tonic),
                Some(HarmonicRole::Tonic | HarmonicRole::NonFunctional) | None => None,
            };
            if let Some(local_tonic) = local_tonic {
                let target_chord = context
                    .next_chord
                    .filter(|next| next.root.pitch_class() == local_tonic.pitch_class());
                classification.perspective = Some(tonal_perspective(
                    global_tonic,
                    local_tonic,
                    target_chord.map_or(TonalMode::Unknown, target_mode),
                ));
            }
        }
        interpretation.classification = classification;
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

/// The mode of a target.  One named by its bass (Am7/D, the D9sus4 a V may
/// move to) has no third: the triad above says nothing of its mode.
fn target_mode(chord: &ParsedChord) -> TonalMode {
    if chord
        .bass
        .is_some_and(|bass| bass.pitch_class() == chord.root.pitch_class())
    {
        return TonalMode::Unknown;
    }
    tonal_mode(chord)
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

#[allow(clippy::too_many_arguments)]
fn scored(
    interpretation: BlackadderInterpretation,
    alter: String,
    root_override: Option<SpelledNote>,
    bass_preference: Option<bool>,
    intrinsic_score: f64,
    rule_id: &str,
    explanation: &str,
) -> ScoredBlackadder {
    ScoredBlackadder {
        interpretation,
        alter,
        root_override,
        bass_preference,
        intrinsic_score,
        evidence: vec![ScoreEvidence::new(rule_id, intrinsic_score, explanation)],
    }
}

fn observation_score(
    flag: Option<bool>,
    requirements: &mut Vec<BlackadderObservationKind>,
    requirement: BlackadderObservationKind,
    unknown_score: f64,
    true_score: f64,
    false_score: f64,
) -> f64 {
    match flag {
        Some(true) => {
            requirements.retain(|candidate| *candidate != requirement);
            true_score
        }
        Some(false) => {
            // A negative observation resolves the question too: the candidate
            // remains visible for auditability, but is contradicted rather
            // than awaiting more data.
            requirements.retain(|candidate| *candidate != requirement);
            false_score
        }
        None => unknown_score,
    }
}

/// Raise unresolved observation-dependent hypotheses only when the symbolic
/// progression provides no conventional functional explanation.
///
/// These are deliberately small *ranking floors*, not evidence that whole-tone
/// context, split voice leading, or an incidental verticality was observed.
/// The unresolved-observation list remains intact so API users can distinguish
/// "worth showing" from "confirmed".  Conversely, an explicit `false`
/// observation clears that list and therefore can never receive this floor.
fn rank_unresolved_fallbacks(readings: &mut [ScoredBlackadder]) {
    let has_supported_function = readings
        .iter()
        .any(|reading| reading.interpretation.function.is_some());
    if has_supported_function {
        return;
    }

    for reading in readings {
        let interpretation = &reading.interpretation;
        let fallback_score = if interpretation.structure == BlackadderStructure::WholeToneSubset
            && interpretation
                .unresolved_observations
                .contains(&BlackadderObservationKind::MelodicScaleContext)
        {
            Some(0.20)
        } else if interpretation.origin == Some(BlackadderOrigin::SplitVoiceLeading)
            && interpretation
                .unresolved_observations
                .contains(&BlackadderObservationKind::VoiceLeading)
        {
            Some(0.10)
        } else if interpretation.origin == Some(BlackadderOrigin::Incidental)
            && !interpretation.unresolved_observations.is_empty()
        {
            Some(0.05)
        } else {
            None
        };

        let Some(fallback_score) = fallback_score else {
            continue;
        };
        reading.intrinsic_score = fallback_score;
        if let Some(evidence) = reading.evidence.first_mut() {
            // `ScoreEvidence` explains the final emission contribution.  Keep
            // the stable family rule id, but make clear that this is a
            // low-confidence fallback caused by the absence of a better
            // chord-symbol explanation, not a positive observation.
            evidence.contribution = fallback_score;
            evidence.explanation.push_str(
                "; retained as a low-confidence fallback because no conventional function is established",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ParsedSymbol;
    use crate::parser::parse_chord;

    fn chord(symbol: &str) -> ParsedChord {
        match parse_chord(symbol).unwrap() {
            ParsedSymbol::Chord(chord) => chord,
            ParsedSymbol::NoChord { .. } | ParsedSymbol::Boundary { .. } => {
                panic!("expected chord")
            }
        }
    }

    #[test]
    fn exact_shape_produces_independent_structural_readings() {
        let input = chord("Daug/C");
        let readings = analyze_blackadder(
            &input,
            BlackadderContext::default(),
            BehaviorProfile::StrictV1,
        );
        assert!(readings.iter().any(|reading| {
            matches!(
                reading.interpretation.structure,
                BlackadderStructure::DominantNinthOmitThirdAndFifth { .. }
            )
        }));
        assert!(readings.iter().any(|reading| {
            reading.interpretation.structure == BlackadderStructure::HalfDiminishedAddNineOmitThird
        }));
        assert!(readings.iter().any(|reading| {
            reading.interpretation.structure == BlackadderStructure::AugmentedSeventhThirdInversion
        }));
        assert!(readings.iter().any(|reading| {
            reading.interpretation.structure == BlackadderStructure::WholeToneSubset
        }));
    }

    #[test]
    fn midi_style_observation_satisfies_deferred_requirement() {
        let input = chord("Daug/C");
        let observations = BlackadderObservations {
            split_voice_leading: Some(true),
            ..BlackadderObservations::default()
        };
        let readings = analyze_blackadder(
            &input,
            BlackadderContext {
                observations: Some(&observations),
                ..BlackadderContext::default()
            },
            BehaviorProfile::StrictV1,
        );
        let split = readings
            .iter()
            .find(|reading| {
                reading.interpretation.origin == Some(BlackadderOrigin::SplitVoiceLeading)
            })
            .unwrap();
        assert!(split.interpretation.unresolved_observations.is_empty());
        assert_eq!(split.intrinsic_score, 4.0);
    }

    #[test]
    fn unresolved_families_rise_only_when_no_function_is_supported() {
        // Bbaug/C has the exact Blackadder pitch set but, unlike Daug/C, does
        // not spell the ten-semitone member as an augmented sixth. With no
        // following chord or key-relative function, the three weak families
        // should be visible near the top while remaining low-confidence.
        let input = chord("Bbaug/C");
        let readings = analyze_blackadder(
            &input,
            BlackadderContext::default(),
            BehaviorProfile::StrictV1,
        );
        let score_for = |predicate: &dyn Fn(&BlackadderInterpretation) -> bool| {
            readings
                .iter()
                .find(|reading| predicate(&reading.interpretation))
                .unwrap()
                .intrinsic_score
        };

        assert_eq!(
            score_for(&|reading| reading.structure == BlackadderStructure::WholeToneSubset),
            0.20
        );
        assert_eq!(
            score_for(&|reading| reading.origin == Some(BlackadderOrigin::SplitVoiceLeading)),
            0.10
        );
        assert_eq!(
            score_for(&|reading| reading.origin == Some(BlackadderOrigin::Incidental)),
            0.05
        );

        // Once the following chord establishes a tritone-substitute function,
        // unknown observations return to their deliberately weak priors.
        let target = chord("B");
        let functional = analyze_blackadder(
            &input,
            BlackadderContext {
                tonic: Some(SpelledNote::parse("B").unwrap()),
                next_chord: Some(&target),
                ..BlackadderContext::default()
            },
            BehaviorProfile::StrictV1,
        );
        assert!(functional.iter().any(|reading| {
            reading.interpretation.function == Some(BlackadderFunction::TritoneSubstitute)
        }));
        assert!(functional.iter().any(|reading| {
            reading.interpretation.structure == BlackadderStructure::WholeToneSubset
                && reading.intrinsic_score == -0.5
        }));
        assert!(functional.iter().any(|reading| {
            reading.interpretation.origin == Some(BlackadderOrigin::SplitVoiceLeading)
                && reading.intrinsic_score == -1.0
        }));
        assert!(functional.iter().any(|reading| {
            reading.interpretation.origin == Some(BlackadderOrigin::Incidental)
                && reading.intrinsic_score == -1.5
        }));
    }
}
