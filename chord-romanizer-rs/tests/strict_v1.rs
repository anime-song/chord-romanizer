use chord_romanizer::structure::{formula, spelled_tones_for};
use chord_romanizer::{
    AlternateKind, AnnotatedEvent, BehaviorProfile, BlackadderFunction, BlackadderObservationKind,
    BlackadderOrigin, BlackadderStructure, ChordDegree, ChordInterpreter, DominantRelation,
    HarmonicRole, HarmonicSource, HybridKind, InterpretationFamily, InterpretationKind,
    KeyBoundaryPolicy, ParsedChord, ParsedSymbol, ProgressionItem, ResolutionType, Romanizer,
    RomanizerOptions, SlashClassification, SpelledNote, TonalMode, TonalScope, parse_chord,
};

fn chord(symbol: &str) -> ParsedChord {
    match parse_chord(symbol).unwrap() {
        ParsedSymbol::Chord(chord) => chord,
        ParsedSymbol::NoChord { .. } | ParsedSymbol::Boundary { .. } => {
            panic!("expected chord: {symbol}")
        }
    }
}

fn item(symbol: &str) -> ProgressionItem {
    ProgressionItem::new(parse_chord(symbol).unwrap())
}

#[test]
fn half_diminished_tonic_neighbor_prefers_common_tone_decoration() {
    let romanizer = Romanizer::new("C").unwrap();
    let progression = [item("C#m7-5"), item("CM7")];
    let result = romanizer.annotate_progression(&progression);

    assert_eq!(result[0].normalized_symbol, "C#m7-5");
    let common_tone = result[0]
        .harmonic_interpretations
        .iter()
        .find(|interpretation| {
            interpretation
                .classification
                .families
                .contains(&InterpretationFamily::CommonToneNeighbor)
        })
        .unwrap();
    assert_eq!(
        common_tone.classification.role,
        Some(HarmonicRole::NonFunctional)
    );
    assert!(
        common_tone
            .classification
            .families
            .contains(&InterpretationFamily::ChromaticApproach)
    );

    let best = romanizer.analyze_top_k_interpretations(&progression, 1);
    assert!(
        best[0].selections[0].harmonic_classifications[0]
            .families
            .contains(&InterpretationFamily::CommonToneNeighbor)
    );
    let display = romanizer.display_progression(&progression);
    assert_eq!(display[0].combined_label, "C#m7-5 [#im7-5|CT]");

    let g_romanizer = Romanizer::new("G").unwrap();
    let prolonged = [item("C#:m7-5/G"), item("C#:m7-5"), item("C:M7")];
    let prolonged_best = g_romanizer.analyze_top_k_interpretations(&prolonged, 1);
    for selection in &prolonged_best[0].selections[..2] {
        assert_eq!(
            selection.harmonic_classifications[0].role,
            Some(HarmonicRole::NonFunctional)
        );
        assert!(
            selection.harmonic_classifications[0]
                .families
                .contains(&InterpretationFamily::CommonToneNeighbor)
        );
    }
    let prolonged_labels: Vec<_> = g_romanizer
        .display_progression(&prolonged)
        .into_iter()
        .map(|display| display.combined_label)
        .collect();
    assert_eq!(
        prolonged_labels,
        [
            "C#:m7-5/G [#ivm7-5|CT]",
            "C#:m7-5 [#ivm7-5|CT]",
            "C:M7 [IVM7]",
        ]
    );
}

#[test]
fn raised_four_half_diminished_requires_a_dominant_destination_for_pd() {
    let d_romanizer = Romanizer::new("D").unwrap();
    let common_tone_progression = [item("G#m7-5"), item("D/A")];
    let common_tone_path = d_romanizer.analyze_top_k_interpretations(&common_tone_progression, 1);
    let common_tone = &common_tone_path[0].selections[0].harmonic_classifications[0];
    assert_eq!(common_tone.role, Some(HarmonicRole::NonFunctional));
    assert!(
        common_tone
            .families
            .contains(&InterpretationFamily::CommonToneNeighbor)
    );
    assert_eq!(
        d_romanizer.display_progression(&common_tone_progression)[0].combined_label,
        "G#m7-5 [#ivm7-5|CT]"
    );

    let e_romanizer = Romanizer::new("E").unwrap();
    let chromatic_progression = [item("A#m7-5"), item("Am7")];
    let chromatic_path = e_romanizer.analyze_top_k_interpretations(&chromatic_progression, 1);
    let chromatic = &chromatic_path[0].selections[0].harmonic_classifications[0];
    assert_eq!(chromatic.role, Some(HarmonicRole::NonFunctional));
    assert!(
        chromatic
            .families
            .contains(&InterpretationFamily::ChromaticApproach)
    );
    assert!(
        chromatic
            .families
            .contains(&InterpretationFamily::VoiceLeadingRequired)
    );
    assert_eq!(
        e_romanizer.display_progression(&chromatic_progression)[0].combined_label,
        "A#m7-5 [#ivm7-5|VL]"
    );

    let d_predominant = [item("G#m7-5"), item("A7"), item("D")];
    assert_eq!(
        d_romanizer.display_progression(&d_predominant)[0].combined_label,
        "G#m7-5 [#ivm7-5|PD]"
    );
    let e_predominant = [item("A#m7-5"), item("B7"), item("E")];
    assert_eq!(
        e_romanizer.display_progression(&e_predominant)[0].combined_label,
        "A#m7-5 [#ivm7-5|PD]"
    );
}
#[test]
fn display_api_formats_the_selected_functional_path() {
    let progression = [
        item("Bm7"),
        item("Eaug/A#"),
        item("AM7"),
        item("G#aug/D"),
        item("C#m7"),
        item("Am7"),
        item("Baug/F"),
        item("A/B"),
        item("E/G#"),
    ];
    let display = Romanizer::new("E")
        .unwrap()
        .display_progression(&progression);

    assert_eq!(
        display
            .iter()
            .map(|item| item.combined_label.as_str())
            .collect::<Vec<_>>(),
        [
            "Bm7 [ii7/IV|PD]",
            "Eaug/Bb [bV7(9,#11)|subV/IV]",
            "AM7 [IVM7|I/IV]",
            "G#aug/D [bVII7(9,#11)|subV/vi]",
            "C#m7 [vi7|i/vi]",
            "Am7 [iv7|SDm]",
            "Baug/F [bII7(9,#11)|subV/I]",
            "A/B [V9sus4|D]",
            "E/G# [I6|T]",
        ]
    );
    assert_eq!(display[1].function_label.as_deref(), Some("subV/IV"));
    assert_eq!(display[1].role_label.as_deref(), Some("D"));
    assert_eq!(display[2].local_label.as_deref(), Some("I/IV"));
}

#[test]
fn altered_tensions_create_only_the_written_pitch_classes() {
    let parsed = chord("C7(b9,#11)");
    let formula = formula(&parsed, BehaviorProfile::StrictV1).unwrap();
    let mut semitones: Vec<_> = formula
        .tones
        .iter()
        .map(|tone| tone.semitones.rem_euclid(12))
        .collect();
    semitones.sort_unstable();
    assert_eq!(semitones, [0, 1, 4, 6, 7, 10]);
    assert!(
        !formula
            .tones
            .iter()
            .any(|tone| { tone.degree == ChordDegree::Ninth && tone.alteration == 0 })
    );
}

#[test]
fn augmented_and_diminished_formulas_drive_inversion_and_spelling() {
    let interpreter = ChordInterpreter::new(BehaviorProfile::StrictV1);
    let augmented = chord("Caug/G#");
    let analysis = interpreter.analyze_slash_chord(&augmented, None);
    assert_eq!(
        analysis.slash_classification,
        SlashClassification::Inversion
    );

    let diminished = chord("Cdim/Gb");
    let tones = spelled_tones_for(
        &diminished,
        SpelledNote::parse("C").unwrap(),
        BehaviorProfile::StrictV1,
    );
    assert_eq!(
        tones[&SpelledNote::parse("Gb").unwrap().pitch_class()].to_string(),
        "Gb"
    );

    let diminished_seventh = chord("Cdim7");
    let mut intervals: Vec<_> = formula(&diminished_seventh, BehaviorProfile::StrictV1)
        .unwrap()
        .tones
        .iter()
        .map(|tone| tone.semitones.rem_euclid(12))
        .collect();
    intervals.sort_unstable();
    assert_eq!(intervals, [0, 3, 6, 9]);
}

#[test]
fn unknown_quality_does_not_fall_back_to_major_triad() {
    let unknown = chord("Cfoobar/E");
    assert!(formula(&unknown, BehaviorProfile::StrictV1).is_none());
    let analysis =
        ChordInterpreter::new(BehaviorProfile::StrictV1).analyze_slash_chord(&unknown, None);
    assert_eq!(
        analysis.slash_classification,
        SlashClassification::Indeterminate
    );
}

#[test]
fn midi_marker_colon_quality_preserves_inversion_spelling() {
    let result = Romanizer::new("G")
        .unwrap()
        .annotate_progression(&[item("B:7/D#")]);

    assert_eq!(
        result[0].slash_classification,
        SlashClassification::Inversion
    );
    assert_eq!(result[0].degree_bass.unwrap().to_string(), "#V");
    assert_eq!(result[0].symbol_fixed, "B:7/D#");
    assert_eq!(result[0].theoretical_symbol, "B:7/D#");
}

#[test]
fn unresolved_midi_marker_two_five_does_not_respell_borrowed_minor() {
    let result = Romanizer::new("E").unwrap().annotate_progression(&[
        item("C:m7(9)"),
        item("C:m7/F"),
        item("D:sus4"),
    ]);

    assert!(result[0].is_ii_v_start);
    assert!(!result[2].is_resolution_target);
    assert_eq!(result[0].degree_root.to_string(), "bVI");
    assert_eq!(result[0].symbol_fixed, "C:m7(9)");
}

#[test]
fn normalized_symbol_is_rendered_from_the_ast() {
    let romanizer = Romanizer::new("C").unwrap();
    let lowercase = romanizer.annotate_progression(&[item("c#/g#")]);
    assert_eq!(lowercase[0].normalized_symbol, "Db/Ab");

    let redundant = romanizer.annotate_progression(&[item("C/B#")]);
    assert_eq!(redundant[0].chord.original_symbol, "C/B#");
    assert_eq!(redundant[0].normalized_symbol, "C");
    assert_eq!(redundant[0].degree_bass, None);
}

#[test]
fn flat_root_and_slash_bass_are_spelled_as_a_pair() {
    let progression = [item("F#/G#")];
    let romanizer = Romanizer::new("G").unwrap();
    let result = romanizer.annotate_progression(&progression);

    assert_eq!(result[0].degree_root.to_string(), "bI");
    assert_eq!(result[0].degree_bass.unwrap().to_string(), "bII");
    assert_eq!(result[0].normalized_symbol, "Gb/Ab");
    assert_eq!(result[0].theoretical_symbol, "Gb/Ab");

    let display = romanizer.display_progression(&progression);
    assert_eq!(display[0].combined_label, "Gb/Ab [bII9sus4|S]");
}

#[test]
fn suspended_hybrid_uses_key_respelled_bass_for_functional_label() {
    let romanizer = Romanizer::new("Db").unwrap();
    let result = romanizer.annotate_progression(&[item("Ebm7/G#")]);
    let written = romanizer.annotate_progression(&[item("Ebm7/Ab")]);

    assert_eq!(result[0].symbol_fixed, "Ebm7/Ab");
    assert_eq!(result[0].alter.as_deref(), Some("V9sus4"));
    assert_eq!(result[0].alter, written[0].alter);

    let suspended = result[0]
        .functional_interpretations
        .iter()
        .find(|interpretation| interpretation.hybrid_kind == HybridKind::SusFourNine)
        .expect("9sus4 interpretation");
    assert_eq!(
        suspended.effective_root,
        Some(SpelledNote::parse("Ab").unwrap())
    );
    assert_eq!(suspended.label, "V9sus4");
    assert_eq!(
        suspended
            .classification
            .local_degree
            .expect("functional degree")
            .to_string(),
        "V"
    );

    let display = romanizer.display_progression(&[item("Ebm7/G#")]);
    assert_eq!(display[0].symbol, "Ebm7/Ab");
    assert_eq!(display[0].global_label, "V9sus4");
    assert_eq!(display[0].function_label.as_deref(), Some("D"));
}

#[test]
fn no_chord_is_aligned_and_transparent_but_boundary_is_not() {
    let romanizer = Romanizer::new("C").unwrap();
    let transparent = [item("Dm7"), item("N.C."), item("G7")];
    let events = romanizer.annotate_events(&transparent);
    assert_eq!(events.len(), 3);
    assert!(matches!(events[1], AnnotatedEvent::NoChord { .. }));
    assert!(romanizer.annotate_progression(&transparent)[0].is_ii_v_start);

    let split = [
        item("Dm7"),
        ProgressionItem::boundary("long silence"),
        item("G7"),
    ];
    assert!(!romanizer.annotate_progression(&split)[0].is_ii_v_start);
}

#[test]
fn key_boundary_policy_is_explicit() {
    let c = SpelledNote::parse("C").unwrap();
    let g = SpelledNote::parse("G").unwrap();
    let progression = [
        ProgressionItem::in_key(parse_chord("Dm7").unwrap(), c),
        ProgressionItem::in_key(parse_chord("G7").unwrap(), g),
    ];

    let strict = Romanizer::new("C").unwrap();
    assert!(!strict.annotate_progression(&progression)[0].is_ii_v_start);

    let mut options = RomanizerOptions::new("C").unwrap();
    options.key_boundary_policy = KeyBoundaryPolicy::Continue;
    let continuous = Romanizer::with_options(options).unwrap();
    assert!(continuous.annotate_progression(&progression)[0].is_ii_v_start);
}

#[test]
fn contextual_augmented_candidates_are_not_collapsed_early() {
    let interpreter = ChordInterpreter::new(BehaviorProfile::StrictV1);
    let candidates = interpreter.analyze_slash_candidates(&chord("Eaug/D"), None);
    assert!(candidates.len() >= 7);
    assert!(
        candidates
            .iter()
            .any(|candidate| candidate.analysis.kind == HybridKind::Blackadder)
    );
    assert!(
        candidates
            .iter()
            .any(|candidate| candidate.analysis.kind == HybridKind::HalfDiminishedNine)
    );

    let romanizer = Romanizer::new("C").unwrap();
    let result = romanizer.annotate_progression(&[item("Eaug/D")]);
    assert!(result[0].functional_interpretations.len() >= 7);
    assert!(
        romanizer.build_lattice(&[item("Eaug/D")]).layers[0]
            .candidates
            .len()
            > candidates.len()
    );
}

#[test]
fn blackadder_k_best_retains_function_in_each_path() {
    // C@ -> B is the characteristic semitone-down target of a tritone
    // substitute.  Other structurally valid readings remain in lower paths.
    let progression = [item("Daug/C"), item("B")];
    let romanizer = Romanizer::new("B").unwrap();
    // The newly ranked augmented-sixth resolution is a stronger contextual
    // candidate than the algebraic aug7 inversion, so inspect a slightly
    // wider structural list here. User-facing semantic top-k has a separate
    // test that keeps the augmented-sixth reading inside the first five.
    let paths = romanizer.analyze_top_k(&progression, 8);

    let top_blackadder = paths[0].selections[0].blackadder.as_ref().unwrap();
    assert_eq!(
        top_blackadder.function,
        Some(BlackadderFunction::TritoneSubstitute)
    );
    assert!(paths.iter().any(|path| {
        path.selections[0]
            .blackadder
            .as_ref()
            .is_some_and(|reading| {
                reading.structure == BlackadderStructure::AugmentedSeventhThirdInversion
            })
    }));
    assert!(paths[0].evidence.iter().any(|evidence| {
        evidence.rule_id == "builtin.blackadder.transition.tritone_substitute"
    }));
}

#[test]
fn blackadder_lookahead_uses_next_slash_chords_effective_root() {
    let progression = [
        item("G#:aug/D"),
        item("B/C#"),
        item("Bb/C"),
        item("E:aug/A#"),
        item("A/B"),
        item("E"),
    ];
    let result = Romanizer::new("E")
        .unwrap()
        .annotate_progression(&progression);

    assert_eq!(result[0].symbol_fixed, "G#:aug/D");
    assert_eq!(result[0].hybrid_kind, Some(HybridKind::Blackadder));
    assert_eq!(result[0].alter.as_deref(), Some("bVII7(9,#11)"));
    let first = result[0]
        .functional_interpretations
        .iter()
        .filter_map(|interpretation| interpretation.blackadder.as_ref())
        .find(|reading| reading.function == Some(BlackadderFunction::TritoneSubstitute))
        .unwrap();
    assert_eq!(
        first
            .classification
            .perspective
            .as_ref()
            .unwrap()
            .local_tonic,
        SpelledNote::parse("C#").unwrap()
    );

    assert_eq!(result[3].symbol_fixed, "E:aug/A#");
    assert_eq!(
        result[3].hybrid_kind,
        Some(HybridKind::SecondaryDominantThirdInBass)
    );
    assert_eq!(result[3].alter.as_deref(), Some("II7(9,#11)/#IV"));
    let second = result[3]
        .functional_interpretations
        .iter()
        .filter_map(|interpretation| interpretation.blackadder.as_ref())
        .find(|reading| reading.function == Some(BlackadderFunction::SecondaryDominant))
        .unwrap();
    assert_eq!(
        second
            .classification
            .perspective
            .as_ref()
            .unwrap()
            .local_tonic,
        SpelledNote::parse("B").unwrap()
    );
}

#[test]
fn blackadder_spelling_uses_the_canonical_bass() {
    let progression = [item("Bm7"), item("Eaug/A#"), item("AM7")];
    let result = Romanizer::new("E")
        .unwrap()
        .annotate_progression(&progression);

    assert!(result[0].is_ii_v_start);
    assert_eq!(result[1].symbol_fixed, "Eaug/Bb");
    assert_eq!(result[1].alter.as_deref(), Some("bV7(9,#11)"));
    assert_eq!(result[1].hybrid_kind, Some(HybridKind::Blackadder));
    assert!(
        result[1]
            .functional_interpretations
            .iter()
            .any(|candidate| {
                candidate.blackadder.as_ref().is_some_and(|reading| {
                    reading.function == Some(BlackadderFunction::TritoneSubstitute)
                        && reading.target_root == Some(SpelledNote::parse("A").unwrap())
                })
            })
    );
    assert!(result[2].is_resolution_target);
}

#[test]
fn blackadder_looks_through_one_prolonging_dominant() {
    let progression = [item("Am7"), item("Baug/F"), item("A/B"), item("E/G#")];
    let romanizer = Romanizer::new("E").unwrap();
    let result = romanizer.annotate_progression(&progression);

    assert_eq!(result[1].symbol_fixed, "Baug/F");
    assert_eq!(result[1].alter.as_deref(), Some("bII7(9,#11)"));
    assert_eq!(result[1].hybrid_kind, Some(HybridKind::Blackadder));
    assert_eq!(result[2].alter.as_deref(), Some("V9sus4"));
    assert_eq!(result[3].roman, "I/III");

    let paths = romanizer.analyze_top_k(&progression, 1);
    assert_eq!(
        paths[0].selections[1]
            .blackadder
            .as_ref()
            .and_then(|reading| reading.function),
        Some(BlackadderFunction::TritoneSubstitute)
    );
    assert!(
        paths[0]
            .evidence
            .iter()
            .any(|evidence| { evidence.rule_id == "builtin.progression.dominant_prolongation" })
    );

    // The incomplete half-diminished reading is selected only when its bass
    // moves up a perfect fourth to an immediate dominant: F#ø(add9) -> B7.
    let romanizer = Romanizer::new("C").unwrap();
    let predominant = romanizer.annotate_progression(&[item("Caug/F#"), item("B7")]);
    assert_eq!(
        predominant[0].hybrid_kind,
        Some(HybridKind::HalfDiminishedNine)
    );
    assert_eq!(predominant[0].alter.as_deref(), Some("#IVm7-5(9)"));

    // Dominant quality by itself is insufficient when the roots do not form
    // iiø-V. The structural candidate remains available for inspection, but
    // it must not become the 1-best label.
    let unrelated = romanizer.annotate_progression(&[item("Caug/F#"), item("G7")]);
    assert_eq!(
        unrelated[0].hybrid_kind,
        Some(HybridKind::SecondaryDominantThirdInBass)
    );
    assert_eq!(unrelated[0].alter.as_deref(), Some("II7(9,#11)/#IV"));
    assert!(
        unrelated[0]
            .functional_interpretations
            .iter()
            .any(
                |candidate| candidate.blackadder.as_ref().is_some_and(|reading| {
                    reading.structure == BlackadderStructure::HalfDiminishedAddNineOmitThird
                        && reading.function.is_none()
                })
            )
    );

    let isolated = romanizer.annotate_progression(&[item("Caug/F#")]);
    assert_ne!(
        isolated[0].hybrid_kind,
        Some(HybridKind::HalfDiminishedNine)
    );
}

#[test]
fn blackadder_rotation_is_not_a_separate_interpretation_axis() {
    let romanizer = Romanizer::new("G").unwrap();
    let progression = [item("G#aug/F#"), item("GM7/D")];
    let result = romanizer.annotate_progression(&progression);

    // Preserve the caller's spelling, but orient the public augmented shape at
    // the member a tritone above the bass: Caug/F#.
    assert_eq!(result[0].chord.original_symbol, "G#aug/F#");
    assert_eq!(result[0].normalized_symbol, "Caug/F#");
    for reading in result[0]
        .functional_interpretations
        .iter()
        .filter_map(|interpretation| interpretation.blackadder.as_ref())
    {
        assert_eq!(
            reading.written_upper_root,
            SpelledNote::parse("G#").unwrap()
        );
        assert_eq!(
            reading.canonical_upper_root,
            SpelledNote::parse("C").unwrap()
        );
        assert_eq!(reading.canonical_bass, SpelledNote::parse("F#").unwrap());
    }
}

#[test]
fn notation_only_alternates_do_not_consume_k_best_states() {
    // F# in C has both #IV and bV degree spellings, making the enharmonic
    // notation metadata observable in this test.
    let romanizer = Romanizer::new("C").unwrap();
    let progression = [item("F#aug/C"), item("CM7")];
    let annotations = romanizer.annotate_progression(&progression);

    // StrictV1 never suggests dropping an explicitly written bass.
    assert!(
        !annotations[0]
            .alternates
            .iter()
            .any(|alternate| alternate.kind == AlternateKind::WithoutBass)
    );
    let enharmonic: Vec<_> = annotations[0]
        .alternates
        .iter()
        .filter(|alternate| alternate.kind == AlternateKind::Enharmonic)
        .collect();
    assert!(!enharmonic.is_empty());
    assert!(
        enharmonic
            .iter()
            .all(|alternate| alternate.label.contains('/'))
    );

    // The historical label remains isolated behind the explicit compatibility
    // profile instead of leaking into new analysis output.
    let legacy = Romanizer::with_options(RomanizerOptions::python_019("C").unwrap()).unwrap();
    assert!(
        legacy.annotate_progression(&progression)[0]
            .alternates
            .iter()
            .any(|alternate| alternate.kind == AlternateKind::WithoutBass)
    );

    // It and enharmonic spellings are no longer harmonic/Viterbi states.
    let lattice = romanizer.build_lattice(&progression);
    assert!(lattice.layers.iter().all(|layer| {
        layer.candidates.iter().all(|candidate| {
            !matches!(
                candidate.kind,
                InterpretationKind::EnharmonicDegree | InterpretationKind::RootWithoutBass
            )
        })
    }));

    let semantic = romanizer.analyze_top_k_interpretations(&progression, 5);
    assert_eq!(semantic, lattice.decode_top_k_interpretations(5));
}

#[test]
fn backdoor_and_subdominant_minor_are_distinct_candidates() {
    // In C, Bb@ contains Ab (b6) and resolves by whole tone to I.  Therefore
    // backdoor-dominant and SDm readings are both justified, not aliases.
    let progression = [item("Abaug/Bb"), item("C")];
    let romanizer = Romanizer::new("C").unwrap();
    let lattice = romanizer.build_lattice(&progression);
    let functions: Vec<_> = lattice.layers[0]
        .candidates
        .iter()
        .filter_map(|candidate| {
            candidate
                .blackadder
                .as_ref()
                .and_then(|reading| reading.function)
        })
        .collect();
    assert!(functions.contains(&BlackadderFunction::BackdoorDominant));
    assert!(functions.contains(&BlackadderFunction::SubdominantMinor));

    let backdoor = lattice.layers[0]
        .candidates
        .iter()
        .filter_map(|candidate| candidate.blackadder.as_ref())
        .find(|reading| reading.function == Some(BlackadderFunction::BackdoorDominant))
        .unwrap();
    assert_eq!(backdoor.classification.role, Some(HarmonicRole::Dominant));
    assert_eq!(
        backdoor.classification.dominant_relation,
        Some(DominantRelation::Backdoor)
    );
    assert!(
        backdoor
            .classification
            .families
            .contains(&InterpretationFamily::Backdoor)
    );
    assert!(
        backdoor
            .classification
            .sources
            .contains(&HarmonicSource::SubdominantMinor)
    );
    assert!(
        backdoor
            .classification
            .families
            .contains(&InterpretationFamily::SubdominantMinor)
    );
}

#[test]
fn augmented_sixth_is_a_structure_family_and_predominant_role() {
    let result = Romanizer::new("C")
        .unwrap()
        .annotate_progression(&[item("Daug/C")]);
    let reading = result[0]
        .functional_interpretations
        .iter()
        .filter_map(|interpretation| interpretation.blackadder.as_ref())
        .find(|reading| reading.structure == BlackadderStructure::AugmentedSixth)
        .unwrap();
    assert_eq!(reading.classification.role, Some(HarmonicRole::Predominant));
    assert!(
        reading
            .classification
            .families
            .contains(&InterpretationFamily::AugmentedSixth)
    );
}

#[test]
fn applied_minor_two_five_one_keeps_global_and_local_keys() {
    // In global C, IIIø7-VI7-IIm7 is iiø-V-i when heard from temporary D
    // minor. The local view supplements rather than overwrites the global
    // Roman numerals.
    let progression = [item("Em7-5"), item("A7"), item("Dm7")];
    let romanizer = Romanizer::new("C").unwrap();
    let result = romanizer.annotate_progression(&progression);
    assert_eq!(
        result
            .iter()
            .map(|chord| chord.roman.as_str())
            .collect::<Vec<_>>(),
        ["IIIm7-5", "VI7", "IIm7"]
    );

    let predominant = result[0]
        .harmonic_classifications
        .iter()
        .find(|classification| classification.role == Some(HarmonicRole::Predominant))
        .unwrap();
    let perspective = predominant.perspective.as_ref().unwrap();
    assert_eq!(perspective.global_tonic, SpelledNote::parse("C").unwrap());
    assert_eq!(perspective.local_tonic, SpelledNote::parse("D").unwrap());
    assert_eq!(perspective.local_tonic_degree.to_string(), "II");
    assert_eq!(perspective.scope, TonalScope::Tonicization);
    assert_eq!(perspective.mode, TonalMode::Minor);
    assert!(
        predominant
            .families
            .contains(&InterpretationFamily::AppliedCadence)
    );

    let dominant = result[1]
        .harmonic_classifications
        .iter()
        .find(|classification| classification.role == Some(HarmonicRole::Dominant))
        .unwrap();
    assert_eq!(
        dominant.dominant_relation,
        Some(DominantRelation::FifthRelated)
    );
    assert_eq!(
        dominant.perspective.as_ref().unwrap().local_tonic,
        SpelledNote::parse("D").unwrap()
    );

    let tonic = result[2]
        .harmonic_classifications
        .iter()
        .find(|classification| classification.role == Some(HarmonicRole::Tonic))
        .unwrap();
    assert!(
        tonic
            .families
            .contains(&InterpretationFamily::AppliedCadence)
    );

    // The same common classification is copied into high-level path output.
    let path = romanizer.analyze_top_k_interpretations(&progression, 1);
    assert_eq!(
        path[0].selections[1].harmonic_classifications,
        result[1].harmonic_classifications
    );
}

#[test]
fn tritone_substitute_can_target_a_non_global_local_tonic() {
    // Eb7 is subV of A7 and resolves to Dm. Together with Em7b5 this is a
    // local iiø-subV-i in D minor while the caller's global key stays C.
    let result = Romanizer::new("C").unwrap().annotate_progression(&[
        item("Em7-5"),
        item("Eb7"),
        item("Dm7"),
    ]);
    let substitute = result[1]
        .harmonic_classifications
        .iter()
        .find(|classification| {
            classification.dominant_relation == Some(DominantRelation::TritoneSubstitute)
        })
        .unwrap();
    assert!(
        substitute
            .families
            .contains(&InterpretationFamily::TritoneSubstitute)
    );
    assert!(
        substitute
            .families
            .contains(&InterpretationFamily::AppliedCadence)
    );
    let perspective = substitute.perspective.as_ref().unwrap();
    assert_eq!(perspective.global_tonic, SpelledNote::parse("C").unwrap());
    assert_eq!(perspective.local_tonic, SpelledNote::parse("D").unwrap());
    assert_eq!(perspective.local_tonic_degree.to_string(), "II");
    assert_eq!(perspective.scope, TonalScope::Tonicization);
}

#[test]
fn ordinary_backdoor_dominant_uses_the_common_relation_axis() {
    let result = Romanizer::new("C")
        .unwrap()
        .annotate_progression(&[item("Bb7"), item("CM7")]);
    let backdoor = result[0]
        .harmonic_classifications
        .iter()
        .find(|classification| classification.dominant_relation == Some(DominantRelation::Backdoor))
        .unwrap();
    assert_eq!(backdoor.role, Some(HarmonicRole::Dominant));
    assert_eq!(
        backdoor.perspective.as_ref().unwrap().scope,
        TonalScope::Global
    );
    assert_eq!(result[1].resolution_type, Some(ResolutionType::Backdoor));
}

#[test]
fn text_only_origins_expose_future_observation_requirements() {
    let candidates = ChordInterpreter::new(BehaviorProfile::StrictV1)
        .analyze_slash_candidates(&chord("Daug/C"), None);
    let split = candidates
        .iter()
        .filter_map(|candidate| candidate.analysis.blackadder.as_ref())
        .find(|reading| reading.origin == Some(BlackadderOrigin::SplitVoiceLeading))
        .unwrap();
    assert!(
        split
            .unresolved_observations
            .contains(&BlackadderObservationKind::VoiceLeading)
    );

    let incidental = candidates
        .iter()
        .filter_map(|candidate| candidate.analysis.blackadder.as_ref())
        .find(|reading| reading.origin == Some(BlackadderOrigin::Incidental))
        .unwrap();
    assert!(
        incidental
            .unresolved_observations
            .contains(&BlackadderObservationKind::Timing)
    );
    assert!(
        incidental
            .unresolved_observations
            .contains(&BlackadderObservationKind::PartSeparation)
    );
}

#[test]
fn unresolved_fallback_families_reach_semantic_top_five() {
    // No following chord supports a dominant/predominant function, and the
    // spelling does not create an augmented-sixth candidate. The top five
    // should therefore expose all three observation-dependent explanations
    // instead of filling every slot with unsupported algebraic identities.
    let romanizer = Romanizer::new("C").unwrap();
    let paths = romanizer.analyze_top_k_interpretations(&[item("Bbaug/C")], 5);
    assert_eq!(paths.len(), 5);

    let readings: Vec<_> = paths
        .iter()
        .filter_map(|path| path.selections[0].blackadder.as_ref())
        .collect();
    assert!(
        readings
            .iter()
            .any(|reading| { reading.structure == BlackadderStructure::WholeToneSubset })
    );
    assert!(
        readings
            .iter()
            .any(|reading| { reading.origin == Some(BlackadderOrigin::SplitVoiceLeading) })
    );
    assert!(
        readings
            .iter()
            .any(|reading| { reading.origin == Some(BlackadderOrigin::Incidental) })
    );
}

#[test]
fn final_hybrid_choice_drives_progression_metadata() {
    let romanizer = Romanizer::new("C").unwrap();
    let results = romanizer.annotate_progression(&[item("Faug/B"), item("C")]);
    assert_eq!(
        results[0].hybrid_kind,
        Some(HybridKind::SecondaryDominantThirdInBass)
    );
    assert_eq!(results[1].resolution_type, Some(ResolutionType::Perfect));
}

#[test]
fn only_plain_h_is_accepted_as_a_legacy_b_alias() {
    let parsed = chord("H7");
    assert_eq!(parsed.root.to_string(), "B");
    assert!(parse_chord("Hb7").is_err());
    assert!(parse_chord("H#7").is_err());
}

#[test]
fn reproduce_issue_progression_is_preserved_as_an_ambiguous_analysis() {
    let progression: Vec<_> = ["Cm7-5", "C#m7-5/G", "C#aug/G", "F#m7"]
        .into_iter()
        .map(item)
        .collect();
    let romanizer = Romanizer::new("A").unwrap();
    let results = romanizer.annotate_progression(&progression);

    assert_eq!(results.len(), progression.len());
    for result in &results {
        assert!(parse_chord(&result.normalized_symbol).is_ok());
    }

    let paths = romanizer.build_lattice(&progression).decode_top_k(3);
    assert!(!paths.is_empty());
    assert!(paths.iter().all(|path| path.selections.len() == 4));
}

#[test]
fn ordinary_related_two_five_is_a_ranked_local_key_path() {
    // In global C, F#m7-B7-Em7 is heard as ii-V-i/III even though the
    // displayed degrees remain #IVm7-VII7-iiim7.  The major-mode ii quality
    // does not prevent a minor target from being represented in k-best.
    let progression = [item("F#m7"), item("B7"), item("Em7")];
    let romanizer = Romanizer::new("C").unwrap();
    let paths = romanizer.analyze_top_k_interpretations(&progression, 5);
    assert_eq!(paths.len(), 5);

    let best = &paths[0];
    let predominant = &best.selections[0].harmonic_classifications[0];
    assert_eq!(predominant.role, Some(HarmonicRole::Predominant));
    assert_eq!(predominant.local_degree.unwrap().to_string(), "II");
    assert!(
        predominant
            .families
            .contains(&InterpretationFamily::AppliedCadence)
    );
    let perspective = predominant.perspective.as_ref().unwrap();
    assert_eq!(perspective.local_tonic, SpelledNote::parse("E").unwrap());
    assert_eq!(perspective.local_tonic_degree.to_string(), "III");
    assert_eq!(perspective.mode, TonalMode::Minor);

    assert_eq!(
        best.selections[1].harmonic_classifications[0].role,
        Some(HarmonicRole::Dominant)
    );
    assert_eq!(
        best.selections[2].harmonic_classifications[0].role,
        Some(HarmonicRole::Tonic)
    );
}

#[test]
fn flat_two_major_seventh_keeps_neapolitan_and_modal_candidates() {
    let progression = [item("DbM7"), item("G7"), item("CM7")];
    let romanizer = Romanizer::new("C").unwrap();
    let lattice = romanizer.build_lattice(&progression);
    let first = &lattice.layers[0].candidates;

    assert!(first.iter().any(|candidate| {
        candidate
            .harmonic_classifications
            .iter()
            .any(|classification| {
                classification
                    .families
                    .contains(&InterpretationFamily::Neapolitan)
            })
    }));
    assert!(first.iter().any(|candidate| {
        candidate
            .harmonic_classifications
            .iter()
            .any(|classification| {
                classification
                    .families
                    .contains(&InterpretationFamily::ModalInterchange)
                    && classification.sources.contains(&HarmonicSource::Phrygian)
            })
    }));

    let best = romanizer.analyze_top_k_interpretations(&progression, 1);
    assert!(
        best[0].selections[0].harmonic_classifications[0]
            .families
            .contains(&InterpretationFamily::Neapolitan)
    );
}

#[test]
fn flat_mediant_major_seventh_has_distinct_top_k_meanings() {
    let progression = [item("CM7"), item("EbM7"), item("CM7")];
    let romanizer = Romanizer::new("C").unwrap();
    let lattice = romanizer.build_lattice(&progression);
    let middle = &lattice.layers[1].candidates;

    assert!(middle.iter().any(|candidate| {
        candidate
            .harmonic_classifications
            .iter()
            .any(|classification| {
                classification
                    .families
                    .contains(&InterpretationFamily::ModalInterchange)
                    && classification
                        .sources
                        .contains(&HarmonicSource::ParallelMinor)
            })
    }));
    assert!(middle.iter().any(|candidate| {
        candidate
            .harmonic_classifications
            .iter()
            .any(|classification| {
                classification
                    .families
                    .contains(&InterpretationFamily::ChromaticMediant)
            })
    }));

    let paths = romanizer.analyze_top_k_interpretations(&progression, 3);
    assert_eq!(paths.len(), 3);
    assert!(paths.iter().any(|path| {
        path.selections[1]
            .harmonic_classifications
            .iter()
            .any(|classification| {
                classification
                    .families
                    .contains(&InterpretationFamily::ChromaticMediant)
            })
    }));
}

#[test]
fn chromatic_minor_seventh_line_is_not_forced_into_a_borrowed_key() {
    let romanizer = Romanizer::new("C").unwrap();
    let result = romanizer.annotate_progression(&[item("F#m7"), item("Fm7"), item("Em7")]);

    assert!(
        result[0]
            .harmonic_interpretations
            .iter()
            .any(|interpretation| {
                interpretation
                    .classification
                    .families
                    .contains(&InterpretationFamily::ChromaticApproach)
            })
    );
    assert!(
        result[1]
            .harmonic_interpretations
            .iter()
            .any(|interpretation| {
                interpretation
                    .classification
                    .families
                    .contains(&InterpretationFamily::ChromaticApproach)
            })
    );
}

#[test]
fn applied_leading_tone_is_separate_from_root_position_dominant() {
    let romanizer = Romanizer::new("C").unwrap();
    let result = romanizer.annotate_progression(&[item("F#m7-5"), item("GM7")]);
    let leading_tone = result[0]
        .harmonic_interpretations
        .iter()
        .find(|interpretation| {
            interpretation.classification.dominant_relation == Some(DominantRelation::LeadingTone)
        })
        .unwrap();

    assert_eq!(
        leading_tone
            .classification
            .local_degree
            .unwrap()
            .to_string(),
        "VII"
    );
    assert!(
        leading_tone
            .classification
            .families
            .contains(&InterpretationFamily::AppliedLeadingTone)
    );
    assert_eq!(result[1].resolution_type, Some(ResolutionType::LeadingTone));
}

#[test]
fn fully_diminished_inversion_keeps_leading_tone_and_rootless_dominant_readings() {
    let romanizer = Romanizer::new("C").unwrap();
    let result = romanizer.annotate_progression(&[item("Ebdim7"), item("G")]);
    let interpretations = &result[0].harmonic_interpretations;

    // E-flat diminished contains the same pitch classes as F-sharp
    // diminished.  The written bIII root must therefore not prevent the
    // analyzer from hearing vii°7/V.
    let leading_tone = interpretations
        .iter()
        .find(|interpretation| {
            interpretation.classification.dominant_relation == Some(DominantRelation::LeadingTone)
        })
        .unwrap();
    assert_eq!(
        leading_tone
            .classification
            .local_degree
            .unwrap()
            .to_string(),
        "VII"
    );
    assert_eq!(
        leading_tone
            .classification
            .perspective
            .as_ref()
            .unwrap()
            .local_tonic
            .to_string(),
        "G"
    );

    // The same notes also admit the complementary D7(b9)-without-D reading.
    // These are distinct semantic states even though their sounding pitch set
    // and displayed Roman symbol are identical.
    let rootless = interpretations
        .iter()
        .find(|interpretation| {
            interpretation
                .classification
                .families
                .contains(&InterpretationFamily::RootlessDominantNinth)
        })
        .unwrap();
    assert_eq!(
        rootless.classification.dominant_relation,
        Some(DominantRelation::FifthRelated)
    );
    assert_eq!(
        rootless.classification.local_degree.unwrap().to_string(),
        "V"
    );
    assert_eq!(result[1].resolution_type, Some(ResolutionType::LeadingTone));
}

#[test]
fn diminished_before_two_minor_retains_three_competing_meanings_in_top_k() {
    let romanizer = Romanizer::new("C").unwrap();
    let progression = [item("C"), item("Cdim7"), item("Dm7")];
    let result = romanizer.annotate_progression(&progression);
    let middle = &result[1].harmonic_interpretations;

    for family in [
        InterpretationFamily::RootlessDominantNinth,
        InterpretationFamily::PassingDiminished,
        InterpretationFamily::TonicSubstitute,
    ] {
        assert!(
            middle
                .iter()
                .any(|interpretation| { interpretation.classification.families.contains(&family) }),
            "missing diminished interpretation family {family:?}"
        );
    }

    // Top-k is the user-facing ambiguity contract.  The candidates must not
    // merely exist deep in the lattice; all three musically different
    // readings should be reachable in a small result set.
    let paths = romanizer.analyze_top_k_interpretations(&progression, 5);
    for family in [
        InterpretationFamily::RootlessDominantNinth,
        InterpretationFamily::PassingDiminished,
        InterpretationFamily::TonicSubstitute,
    ] {
        assert!(
            paths.iter().any(|path| {
                path.selections[1]
                    .harmonic_classifications
                    .iter()
                    .any(|classification| classification.families.contains(&family))
            }),
            "top-5 omitted diminished interpretation family {family:?}"
        );
    }
}

#[test]
fn descending_chromatic_diminished_displays_as_passing() {
    let romanizer = Romanizer::new("G").unwrap();
    let progression = [item("Bm7"), item("Bb:dim7"), item("Am7")];
    let paths = romanizer.analyze_top_k_interpretations(&progression, 1);

    assert!(
        paths[0].selections[1].harmonic_classifications[0]
            .families
            .contains(&InterpretationFamily::PassingDiminished)
    );

    let display = romanizer.display_progression(&progression);
    assert_eq!(display[1].combined_label, "Bb:dim7 [biiidim7|passdim]");
}

#[test]
fn chromatic_and_common_tone_diminished_patterns_are_ranked_by_context() {
    let romanizer = Romanizer::new("C").unwrap();

    let passing =
        romanizer.analyze_top_k_interpretations(&[item("Em7"), item("Ebdim7"), item("Dm7")], 1);
    assert!(
        passing[0].selections[1].harmonic_classifications[0]
            .families
            .contains(&InterpretationFamily::PassingDiminished)
    );

    let neighbor =
        romanizer.analyze_top_k_interpretations(&[item("C"), item("Cdim7"), item("C")], 1);
    assert!(
        neighbor[0].selections[1].harmonic_classifications[0]
            .families
            .contains(&InterpretationFamily::CommonToneDiminished)
    );
    assert!(
        neighbor[0].selections[1].harmonic_classifications[0]
            .families
            .contains(&InterpretationFamily::AuxiliaryDiminished)
    );
}

#[test]
fn diminished_symmetry_rules_do_not_apply_to_incomplete_diminished_chords() {
    let romanizer = Romanizer::new("C").unwrap();
    for symbol in ["Ebdim", "Ebm7-5"] {
        let result = romanizer.annotate_progression(&[item(symbol), item("G")]);
        assert!(
            result[0]
                .harmonic_interpretations
                .iter()
                .all(|interpretation| {
                    !interpretation
                        .classification
                        .families
                        .contains(&InterpretationFamily::RootlessDominantNinth)
                }),
            "{symbol} was incorrectly treated as a symmetric dim7"
        );
    }
}

#[test]
fn diminished_chord_is_not_accepted_as_a_tonic_resolution_target() {
    let romanizer = Romanizer::new("C").unwrap();

    for progression in [[item("G7"), item("Cdim")], [item("Bdim7"), item("Cdim")]] {
        let result = romanizer.annotate_progression(&progression);
        assert!(!result[1].is_resolution_target);
        assert_eq!(result[1].resolution_type, None);
        assert!(result[1].harmonic_interpretations.iter().all(
            |interpretation| interpretation.rule_id != "builtin.ordinary.tonicized_target"
        ));
    }
}

#[test]
fn tritone_substitute_related_two_forms_a_coherent_top_ranked_path() {
    // Abm7 is the related ii of Db7 (subV7 of C), not ii of C itself. The
    // global label/local degree must therefore remain bVI while the whole
    // candidate path shares C as its tonal target.
    let progression = [item("Abm7"), item("Db7"), item("C")];
    let romanizer = Romanizer::new("C").unwrap();
    let result = romanizer.annotate_progression(&progression);
    let related_two = result[0]
        .harmonic_interpretations
        .iter()
        .find(|interpretation| {
            interpretation
                .classification
                .families
                .contains(&InterpretationFamily::TritoneSubstituteRelatedTwo)
        })
        .unwrap();

    assert_eq!(
        related_two.classification.role,
        Some(HarmonicRole::Predominant)
    );
    assert_eq!(
        related_two.classification.local_degree.unwrap().to_string(),
        "bVI"
    );
    assert_eq!(
        related_two
            .classification
            .perspective
            .as_ref()
            .unwrap()
            .local_tonic
            .to_string(),
        "C"
    );

    let best = romanizer.analyze_top_k_interpretations(&progression, 1);
    assert!(
        best[0].selections[0].harmonic_classifications[0]
            .families
            .contains(&InterpretationFamily::TritoneSubstituteRelatedTwo)
    );
    assert_eq!(
        best[0].selections[1].harmonic_classifications[0].dominant_relation,
        Some(DominantRelation::TritoneSubstitute)
    );
}

#[test]
fn flat_seven_keeps_subdominant_minor_separate_from_backdoor_dominant() {
    let progression = [item("Bb7"), item("C")];
    let romanizer = Romanizer::new("C").unwrap();
    let result = romanizer.annotate_progression(&progression);
    let interpretations = &result[0].harmonic_interpretations;

    assert!(interpretations.iter().any(|interpretation| {
        interpretation.classification.role == Some(HarmonicRole::Subdominant)
            && interpretation
                .classification
                .sources
                .contains(&HarmonicSource::SubdominantMinor)
            && interpretation
                .classification
                .families
                .contains(&InterpretationFamily::SubdominantMinor)
            && interpretation.classification.dominant_relation.is_none()
    }));
    assert!(interpretations.iter().any(|interpretation| {
        interpretation.classification.dominant_relation == Some(DominantRelation::Backdoor)
    }));

    let paths = romanizer.analyze_top_k_interpretations(&progression, 4);
    assert!(paths.iter().any(|path| {
        path.selections[0]
            .harmonic_classifications
            .iter()
            .any(|classification| {
                classification
                    .sources
                    .contains(&HarmonicSource::SubdominantMinor)
                    && classification.dominant_relation.is_none()
            })
    }));
}

#[test]
fn flat_six_to_five_and_flat_two_to_one_prefer_specific_meanings() {
    let romanizer = Romanizer::new("C").unwrap();

    let flat_six = romanizer.analyze_top_k_interpretations(&[item("Ab"), item("G")], 1);
    assert!(
        flat_six[0].selections[0].harmonic_classifications[0]
            .families
            .contains(&InterpretationFamily::SubdominantMinor)
    );
    assert!(
        flat_six[0]
            .evidence
            .iter()
            .any(|evidence| { evidence.rule_id == "builtin.progression.flat_six_to_dominant" })
    );

    let flat_two = romanizer.analyze_top_k_interpretations(&[item("Db"), item("C")], 1);
    assert!(
        flat_two[0].selections[0].harmonic_classifications[0]
            .families
            .contains(&InterpretationFamily::Neapolitan)
    );
    assert!(flat_two[0].evidence.iter().any(|evidence| {
        evidence.rule_id == "builtin.progression.flat_two_neapolitan_to_tonic"
    }));
}

#[test]
fn secondary_dominant_deceptive_resolution_keeps_its_implied_local_key() {
    // In global C, E7 normally targets A. F major is bVI in that temporary
    // A-minor frame, so III7-IV is a secondary V7-bVI deceptive resolution.
    let progression = [item("E7"), item("FM7")];
    let romanizer = Romanizer::new("C").unwrap();
    let annotated = romanizer.annotate_progression(&progression);

    assert!(annotated[1].is_resolution_target);
    assert_eq!(
        annotated[1].resolution_type,
        Some(ResolutionType::Deceptive)
    );

    let best = romanizer.analyze_top_k_interpretations(&progression, 1);
    for selection in &best[0].selections {
        let classification = &selection.harmonic_classifications[0];
        assert!(
            classification
                .families
                .contains(&InterpretationFamily::SecondaryDominantDeceptive)
        );
        assert_eq!(
            classification
                .perspective
                .as_ref()
                .unwrap()
                .local_tonic
                .to_string(),
            "A"
        );
    }
}

#[test]
fn alternate_key_pair_is_a_real_k_best_tonal_state() {
    // The global labels remain bVM7-ivm7 in E, while the selected semantic
    // path may hear the pair as IVM7-IIIm7 in temporary F.  (In C the same
    // pair is bVII-vi, a borrowed chord falling back into the key.)
    let progression = [item("BbM7"), item("Am7")];
    let best = Romanizer::new("E")
        .unwrap()
        .analyze_top_k_interpretations(&progression, 1);

    for selection in &best[0].selections {
        let classification = &selection.harmonic_classifications[0];
        assert!(
            classification
                .families
                .contains(&InterpretationFamily::AlternateKeySequence)
        );
        let perspective = classification.perspective.as_ref().unwrap();
        assert_eq!(perspective.local_tonic.to_string(), "F");
        assert_eq!(perspective.scope, TonalScope::Tonicization);
    }
    assert!(
        best[0].evidence.iter().any(|evidence| {
            evidence.rule_id == "builtin.progression.continue_local_tonal_state"
        })
    );
}

#[test]
fn borrowed_chord_falling_to_a_minor_chord_of_the_key_stays_in_the_key() {
    // Bb-Am and Eb-Dm in C are bVII-vi and bIII-ii: a borrowed chord falling
    // back into the key.  Hearing them as IV-iii of F and of Bb gave the
    // minor chord a temporary key (iii7/IV, and biv7/#VI when Eb was written
    // D#) that nothing around it supports.
    let romanizer = Romanizer::new("C").unwrap();
    for pair in [
        ["BbM7", "Am7"],
        ["EbM7", "Dm7"],
        ["A#M7", "Am7"],
        ["D#", "Dm"],
    ] {
        let progression: Vec<_> = pair.iter().map(|symbol| item(symbol)).collect();
        let display = romanizer.display_progression(&progression);
        assert_eq!(display[1].local_label, None, "{pair:?}");
        assert!(
            display[1]
                .function_label
                .as_deref()
                .is_none_or(|label| !label.contains('/')),
            "{pair:?}: {:?}",
            display[1].function_label
        );
    }
}

#[test]
fn alternate_key_tonic_family_preserves_its_actual_local_degree() {
    // In global E, Am7-Bm7 can be local ii-iii in temporary G (bIII).
    // Bm7 belongs to the broad tonic-function family there, but it is not the
    // local tonic itself and must therefore never display as I/bIII.
    let progression = [item("Am7"), item("Bm7"), item("CM7"), item("D")];
    let display = Romanizer::new("E")
        .unwrap()
        .display_progression(&progression);

    assert_eq!(display[0].combined_label, "Am7 [ii7/bIII|PD]");
    assert_eq!(display[1].global_label, "v7");
    assert_eq!(display[1].local_label.as_deref(), Some("iii7/bIII"));
    assert_eq!(display[1].function_label.as_deref(), Some("iii7/bIII"));
    assert_eq!(display[1].role_label.as_deref(), Some("T"));
    assert_eq!(display[1].combined_label, "Bm7 [v7|iii7/bIII]");
}

#[test]
fn k_best_can_preserve_several_temporary_key_spans() {
    // Abstract regression for a progression that successively supports
    // global ii-iii, temporary-Eb ii-iii and iv-V, then temporary-A V-bVI.
    // The exact local-state path need not be top-1 because global modal
    // readings remain valid, but it must be available in the compact top-3.
    let progression = [
        item("Dm7"),
        item("Em7"),
        item("Fm7"),
        item("Gm7"),
        item("Abm7"),
        item("Bb7"),
        item("E7"),
        item("FM7"),
    ];
    let paths = Romanizer::new("C")
        .unwrap()
        .analyze_top_k_interpretations(&progression, 3);

    assert!(paths.iter().any(|path| {
        let local_tonic = |event_index: usize| {
            path.selections[event_index].harmonic_classifications[0]
                .perspective
                .as_ref()
                .map(|perspective| perspective.local_tonic.to_string())
        };
        local_tonic(2).as_deref() == Some("Eb")
            && local_tonic(3).as_deref() == Some("Eb")
            && local_tonic(4).as_deref() == Some("Eb")
            && local_tonic(5).as_deref() == Some("Eb")
            && local_tonic(6).as_deref() == Some("A")
            && local_tonic(7).as_deref() == Some("A")
    }));
}

#[test]
fn minor_third_suspended_planing_prefers_constant_structure() {
    let progression = [
        item("Eb/F"),
        item("Gb/Ab"),
        item("A/B"),
        item("C/D"),
        item("Eb/F"),
        item("G"),
    ];
    let romanizer = Romanizer::new("G").unwrap();
    let best = romanizer.analyze_top_k_interpretations(&progression, 1);

    for selection in &best[0].selections[..5] {
        assert_eq!(selection.hybrid_kind, Some(HybridKind::SusFourNine));
        let classification = &selection.harmonic_classifications[0];
        assert_eq!(classification.role, Some(HarmonicRole::NonFunctional));
        assert!(classification.sources.contains(&HarmonicSource::Chromatic));
        assert!(
            classification
                .families
                .contains(&InterpretationFamily::ConstantStructure)
        );
        assert!(selection.evidence.iter().any(|evidence| {
            evidence.rule_id == "builtin.progression.constant_structure.minor_third"
        }));
    }

    let labels: Vec<_> = romanizer
        .display_progression(&progression)
        .into_iter()
        .map(|display| display.combined_label)
        .collect();
    assert_eq!(
        labels,
        [
            "Eb/F [bVII9sus4|CS]",
            "Gb/Ab [bII9sus4|CS]",
            "A/B [III9sus4|CS]",
            "C/D [V9sus4|CS]",
            "Eb/F [bVII9sus4|CS]",
            "G [I|T]",
        ]
    );

    for enharmonic_middle in ["F#/G#", "Gb/G#"] {
        let enharmonic = [
            item("Eb/F"),
            item(enharmonic_middle),
            item("A/B"),
            item("C/D"),
            item("Eb/F"),
            item("G"),
        ];
        let enharmonic_best = romanizer.analyze_top_k_interpretations(&enharmonic, 1);
        assert!(
            enharmonic_best[0].selections[1].harmonic_classifications[0]
                .families
                .contains(&InterpretationFamily::ConstantStructure)
        );
        assert_eq!(
            romanizer.display_progression(&enharmonic)[1].combined_label,
            "Gb/Ab [bII9sus4|CS]"
        );
    }

    let isolated = [item("C/D"), item("G")];
    let isolated_best = romanizer.analyze_top_k_interpretations(&isolated, 1);
    assert!(
        isolated_best[0].selections[0]
            .harmonic_classifications
            .iter()
            .all(|classification| !classification
                .families
                .contains(&InterpretationFamily::ConstantStructure))
    );
    assert_eq!(
        romanizer.display_progression(&isolated)[0].combined_label,
        "C/D [V9sus4|D]"
    );
}

#[test]
fn suspended_dominant_is_ranked_as_a_semantic_candidate() {
    let progression = [item("Dm7/G"), item("G7"), item("C")];
    let best = Romanizer::new("C")
        .unwrap()
        .analyze_top_k_interpretations(&progression, 1);

    assert_eq!(
        best[0].selections[0].hybrid_kind,
        Some(HybridKind::SusFourNine)
    );
    assert!(
        best[0].selections[0].harmonic_classifications[0]
            .families
            .contains(&InterpretationFamily::SuspendedDominant)
    );
    assert!(
        best[0]
            .evidence
            .iter()
            .any(|evidence| { evidence.rule_id == "builtin.progression.suspension_to_dominant" })
    );
}

#[test]
fn augmented_sixth_candidate_survives_semantic_top_five() {
    let progression = [item("Daug/C"), item("B")];
    let paths = Romanizer::new("C")
        .unwrap()
        .analyze_top_k_interpretations(&progression, 5);

    assert!(paths.iter().any(|path| {
        path.selections[0]
            .blackadder
            .as_ref()
            .is_some_and(|reading| {
                reading.structure == BlackadderStructure::AugmentedSixth
                    && reading
                        .classification
                        .families
                        .contains(&InterpretationFamily::AugmentedSixth)
            })
    }));
}

#[test]
fn augmented_dominant_with_approach_bass_outranks_tritone_substitute() {
    let progression = [item("C"), item("Caug/F#"), item("FM7")];
    let romanizer = Romanizer::new("C").unwrap();
    let result = romanizer.annotate_progression(&progression);
    let display = romanizer.display_progression(&progression);
    let paths = romanizer.analyze_top_k_interpretations(&progression, 3);

    // the bass passes down 5 b5 4, named Gb as the subV reading names it
    assert_eq!(result[1].normalized_symbol, "Caug/Gb");
    assert_eq!(display[1].combined_label, "Caug/Gb [Iaug/bV|V+/IV]");
    let reading = paths[0].selections[1].blackadder.as_ref().unwrap();
    assert_eq!(
        reading.structure,
        BlackadderStructure::AugmentedTriadOverBass
    );
    assert_eq!(
        reading.function,
        Some(BlackadderFunction::SecondaryDominant)
    );
    assert_eq!(
        reading.origin,
        Some(BlackadderOrigin::UpperStructureWithIndependentBass)
    );
    assert_eq!(reading.canonical_bass, SpelledNote::parse("Gb").unwrap());
    assert_eq!(
        reading.effective_root,
        Some(SpelledNote::parse("C").unwrap())
    );
    assert_eq!(reading.target_root, Some(SpelledNote::parse("F").unwrap()));
    assert!(
        reading
            .classification
            .families
            .contains(&InterpretationFamily::ChromaticApproachBass)
    );
    assert!(paths[0].evidence.iter().any(|evidence| {
        evidence.rule_id == "builtin.blackadder.transition.augmented_dominant_approach_bass"
    }));
}
#[test]
fn retained_augmented_upper_structure_gates_bass_only_function() {
    // the V a fourth below B is only in the bass
    let progression = [item("C"), item("Caug"), item("Caug/F#"), item("B")];
    let paths = Romanizer::new("C")
        .unwrap()
        .analyze_top_k_interpretations(&progression, 5);

    assert!(
        paths[0].selections[2]
            .blackadder
            .as_ref()
            .is_some_and(|reading| {
                reading.origin == Some(BlackadderOrigin::SplitVoiceLeading)
                    && reading.function.is_none()
            })
    );
    assert!(paths.iter().any(|path| {
        path.selections[2]
            .harmonic_classifications
            .iter()
            .any(|classification| {
                classification
                    .families
                    .contains(&InterpretationFamily::VoiceLeadingRequired)
            })
    }));
}

#[test]
fn minor_seventh_on_the_tritone_keeps_the_sharp_side_spelling() {
    // "M7" and "m7" once looked alike (the symbol was lowercased), so every
    // minor seventh on the tritone was written flat: Bbm7 for the vi of VI.
    let romanizer = Romanizer::new("E").unwrap();
    let progression = [
        item("EM7"),
        item("G#7"),
        item("A#m7"),
        item("G#/B#"),
        item("AM7"),
    ];
    let result = romanizer.annotate_progression(&progression);
    assert_eq!(result[2].theoretical_symbol, "A#m7");
    assert_eq!(result[2].roman, "#IVm7");

    // the ii of iii in a two-five
    let progression = [item("A#m7"), item("D#7"), item("G#m7")];
    let result = romanizer.annotate_progression(&progression);
    assert_eq!(result[0].theoretical_symbol, "A#m7");
}

#[test]
fn major_seventh_on_the_tritone_stays_flat() {
    let romanizer = Romanizer::new("E").unwrap();
    let progression = [item("EM7"), item("BbM7"), item("AM7")];
    let result = romanizer.annotate_progression(&progression);
    assert_eq!(result[1].theoretical_symbol, "BbM7");
    assert_eq!(result[1].roman, "bVM7");
}

#[test]
fn triad_over_its_ninth_bass_is_spelled_from_the_sus_chord() {
    // G/A in A is A9sus4 (V/IV): its G is the minor seventh above A. The sus
    // chord resolving to D, a sharp key, must not make it #VI (F##).
    for (key, progression, upper) in [
        ("A", ["A", "G/A", "D", "A"], "G/A"),
        ("D", ["D", "C/D", "G", "D"], "C/D"),
        ("E", ["E", "D/E", "A", "E"], "D/E"),
        ("C", ["C", "Bb/C", "F", "C"], "Bb/C"),
        ("Eb", ["Eb", "Db/Eb", "Ab", "Eb"], "Db/Eb"),
    ] {
        let romanizer = Romanizer::new(key).unwrap();
        let items: Vec<_> = progression.iter().map(|symbol| item(symbol)).collect();
        let result = romanizer.annotate_progression(&items);
        assert_eq!(result[1].theoretical_symbol, upper, "in {key}");
        assert_eq!(result[1].alter.as_deref(), Some("I9sus4"), "in {key}");
        let display = romanizer.display_progression(&items);
        assert_eq!(display[1].symbol, upper, "in {key}");
    }
    // the minor seventh over the sus chord's root, wherever the bass stands
    let romanizer = Romanizer::new("E").unwrap();
    let result = romanizer.annotate_progression(&[item("E"), item("Bb/C"), item("F")]);
    assert_eq!(result[1].theoretical_symbol, "Bb/C");
}

#[test]
fn ii_v_follows_the_target_as_spelled_not_as_written() {
    // Pitch classes written with sharps (A#m7 D#7 G#M7 in C) gave the target
    // its own spelling, AbM7 (bVI), but kept the ii-V on the written sharps:
    // A#m7 D#7 as the ii-V of #V.  Written either way, it is one progression.
    let romanizer = Romanizer::new("C").unwrap();
    for written in [
        ["A#m7", "A#m7/D#", "G#M7", "A#m7", "D#7", "G#M7"],
        ["Bbm7", "Bbm7/Eb", "AbM7", "Bbm7", "Eb7", "AbM7"],
    ] {
        let progression: Vec<_> = written.iter().map(|symbol| item(symbol)).collect();
        let display = romanizer.display_progression(&progression);
        let symbols: Vec<_> = display
            .iter()
            .map(|d| d.theoretical_symbol.as_str())
            .collect();
        assert_eq!(
            symbols,
            ["Bbm7", "Bbm7/Eb", "AbM7", "Bbm7", "Eb7", "AbM7"],
            "{written:?}"
        );
        assert_eq!(
            display[4].function_label.as_deref(),
            Some("V/bVI"),
            "{written:?}"
        );
        assert_eq!(
            display[5].function_label.as_deref(),
            Some("I/bVI"),
            "{written:?}"
        );
        // the result still carries the chords as they were written
        let annotated = romanizer.annotate_progression(&progression);
        assert_eq!(annotated[0].chord.original_symbol, written[0]);
        assert_eq!(annotated[0].chord.root.to_string(), &written[0][..2]);
    }
}

#[test]
fn augmented_triad_over_bass_names_its_dominant_root_in_the_key() {
    // Without a semitone resolution of the bass, its name and the roots taken
    // from it came from a sharp default: in Ab, Aaug/Eb before Ab (V of I) was
    // read as D#7(9,b5), ##IV7, and Abaug/D before Eb (V of V) as A#7, ##I7.
    let romanizer = Romanizer::new("Ab").unwrap();
    let progression = [item("Bbm7"), item("Aaug/Eb"), item("Ab")];
    let display = romanizer.display_progression(&progression);
    assert_eq!(display[1].global_label, "V7(9,#11)");
    assert_eq!(display[1].function_label.as_deref(), Some("V/I"));

    let progression = [item("Ebm7"), item("Abaug/D"), item("DbM7/Eb")];
    let display = romanizer.display_progression(&progression);
    assert_eq!(display[1].global_label, "II7(9,#11)/#IV");
    assert_eq!(display[1].function_label.as_deref(), Some("V/V"));
}

#[test]
fn degree_in_a_temporary_key_does_not_follow_the_written_name() {
    // D#m7-Fm7 in F# is ii-iii of C#, the V.  Written F (the pitch class
    // alone), the iii of C# was read from its letter as biv7/V, although the
    // chord itself is spelled E#m7.
    let romanizer = Romanizer::new("F#").unwrap();
    for written in [["F#", "D#m7", "Fm7", "A#m"], ["F#", "D#m7", "E#m7", "A#m"]] {
        let progression: Vec<_> = written.iter().map(|symbol| item(symbol)).collect();
        let display = romanizer.display_progression(&progression);
        assert_eq!(display[2].theoretical_symbol, "E#m7", "{written:?}");
        assert_eq!(
            display[2].function_label.as_deref(),
            Some("iii7/V"),
            "{written:?}"
        );
    }
}

#[test]
fn a_chord_is_spelled_as_the_chord_it_leads_to_names_it() {
    // A repeated chord took no preference from the repetition that resolves:
    // in G, Bbdim7 then Bbdim7/E before B7 was Bbdim7, A#dim7/E.
    let romanizer = Romanizer::new("G").unwrap();
    let progression = [
        item("B"),
        item("Bbdim7"),
        item("Bbdim7/E"),
        item("B7"),
        item("Em"),
    ];
    let display = romanizer.display_progression(&progression);
    assert_eq!(display[1].theoretical_symbol, "A#dim7");
    assert_eq!(display[2].theoretical_symbol, "A#dim7/E");

    // A V, and a ii with its dominant, are named from their target, not from
    // the target's letter leaning sharp or flat: D7 before G in E is bVII7,
    // not C##7, #VI7.
    let romanizer = Romanizer::new("E").unwrap();
    let display = romanizer.display_progression(&[item("E"), item("D7"), item("G")]);
    assert_eq!(display[1].theoretical_symbol, "D7");
    assert_eq!(display[1].global_label, "bVII7");

    // The ii of a tritone substitute stays on its fifth (Gbm7 Cb7 Bb in F)...
    let romanizer = Romanizer::new("F").unwrap();
    let progression = [item("C"), item("F#m7"), item("B7"), item("Bb")];
    let display = romanizer.display_progression(&progression);
    assert_eq!(display[1].theoretical_symbol, "Gbm7");
    assert_eq!(display[2].theoretical_symbol, "Cb7");

    // ...and the ii of the target before a subV on the subV's letter: Fbm7
    // Eb7 Ebb in Db, not Em7.  A ii-V of a diatonic target takes the
    // target's name: Dm7 G7 C in Db, not Ebbm7.
    let romanizer = Romanizer::new("Db").unwrap();
    let progression = [item("Db"), item("F7"), item("Em7"), item("Eb7"), item("D")];
    let display = romanizer.display_progression(&progression);
    assert_eq!(display[2].theoretical_symbol, "Fbm7");
    let progression = [item("Db"), item("A7"), item("Dm7"), item("G7"), item("C")];
    let display = romanizer.display_progression(&progression);
    assert_eq!(display[2].theoretical_symbol, "Dm7");
    assert_eq!(display[3].theoretical_symbol, "G7");
}

#[test]
fn minor_chord_on_the_tritone_rising_a_semitone_stays_sharp() {
    // Rising a semitone took a non-diminished chord to the flat side, the
    // borrowed degree of Eb E7 or Abm7 Am7 in C; a minor chord on the
    // tritone has none, and EM7 F#m7 Gm7 E/G# Am7 in C read Gbm7, bv7.
    let romanizer = Romanizer::new("C").unwrap();
    let progression = [
        item("F#m7b5"),
        item("B7"),
        item("EM7"),
        item("F#m7"),
        item("Gm7"),
        item("Eadd9/G#"),
        item("Am7"),
    ];
    let display = romanizer.display_progression(&progression);
    assert_eq!(display[3].theoretical_symbol, "F#m7");
    assert_eq!(display[3].global_label, "#iv7");

    // the borrowed degrees, and a tritone minor falling to IV, stay flat
    for (written, spelled) in [
        (["C", "Ebm7", "Em7"], "Ebm7"),
        (["C", "Abm7", "Am7"], "Abm7"),
        (["C", "F#m7", "F"], "Gbm7"),
    ] {
        let progression: Vec<_> = written.iter().map(|symbol| item(symbol)).collect();
        let display = romanizer.display_progression(&progression);
        assert_eq!(display[1].theoretical_symbol, spelled, "{written:?}");
    }
}

#[test]
fn minor_chord_rising_to_a_major_one_is_named_as_its_iii() {
    // F#m7 G#m7 AM7 in G, the ii iii IV of E, read Abm7.
    let romanizer = Romanizer::new("G").unwrap();
    let progression: Vec<_> = ["C#m7", "F#m7", "G#m7", "AM7", "B"]
        .iter()
        .map(|s| item(s))
        .collect();
    let display = romanizer.display_progression(&progression);
    assert_eq!(display[2].theoretical_symbol, "G#m7");
    assert_eq!(display[2].global_label, "#i7");

    // the bVII minor, and a chord that only turned minor, stay flat
    for written in [["C", "Bbm7", "B6"], ["Eb", "Ebm", "E"]] {
        let progression: Vec<_> = written.iter().map(|s| item(s)).collect();
        let display = Romanizer::new("C")
            .unwrap()
            .display_progression(&progression);
        assert_eq!(display[1].theoretical_symbol, written[1], "{written:?}");
    }
}

#[test]
fn rootless_dominant_blackadder_is_named_by_its_seventh() {
    // Gaug/C# before D in A, A7(9,#11)/C#: the augmented root is its seventh
    // G, not F## (#VIaug/III), whichever of its three names it was given.
    for (tonic, symbols, expected) in [
        ("A", ["A", "Gaug/C#", "DM7"], "Gaug/C#"),
        ("A", ["A", "Baug/C#", "DM7"], "Gaug/C#"),
        ("F#", ["F#", "Eaug/A#", "BM7"], "Eaug/A#"),
        ("C", ["C", "Bbaug/E", "FM7"], "Bbaug/E"),
        ("Db", ["Db", "Baug/F", "GbM7"], "Cbaug/F"),
    ] {
        let progression: Vec<_> = symbols.iter().map(|s| item(s)).collect();
        let display = Romanizer::new(tonic)
            .unwrap()
            .display_progression(&progression);
        assert_eq!(
            display[1].theoretical_symbol, expected,
            "{tonic} {symbols:?}"
        );
    }
}

#[test]
fn retained_augmented_dominant_over_its_approach_bass_keeps_its_function() {
    // I Iaug Iaug/#IV IV: the V+ is in the retained triad, not in the bass.
    for (tonic, symbols, function) in [
        ("C", ["C", "Caug", "Caug/F#", "FM7"], "V+/IV"),
        ("E", ["EM7", "Eaug", "Eaug/Bb", "AM7"], "V+/IV"),
        ("Ab", ["Cm7", "Faug", "Faug/B", "Bbm7"], "V+/ii"),
    ] {
        let progression: Vec<_> = symbols.iter().map(|s| item(s)).collect();
        let display = Romanizer::new(tonic)
            .unwrap()
            .display_progression(&progression);
        assert_eq!(
            display[2].function_label.as_deref(),
            Some(function),
            "{symbols:?}"
        );
    }
}

#[test]
fn blackadder_over_the_seventh_of_an_augmented_dominant_resolves() {
    // The aug7 reading had no function, and these were SDm or nothing.
    for (tonic, symbols, label, function) in [
        ("G", ["F#aug/C", "G/B"], "Vaug7/IV", "V+/I"),
        ("F", ["Aaug/Eb", "Bb/D"], "Iaug7/bVII", "V+/IV"),
        ("E", ["Caug/F#", "C#m7"], "IIIaug7/II", "V+/vi"),
        ("Eb", ["Gaug/Db", "AbM7"], "Iaug7/bVII", "V+/IV"),
        ("D", ["F#aug/C", "G7"], "Iaug7/bVII", "V+/IV"),
    ] {
        let progression: Vec<_> = symbols.iter().map(|s| item(s)).collect();
        let display = Romanizer::new(tonic)
            .unwrap()
            .display_progression(&progression);
        assert_eq!(display[0].theoretical_symbol, symbols[0]);
        assert_eq!(display[0].global_label, label, "{symbols:?}");
        assert_eq!(
            display[0].function_label.as_deref(),
            Some(function),
            "{symbols:?}"
        );
    }
}

#[test]
fn blackadder_is_a_tritone_substitute_of_a_dominant_too() {
    for (tonic, symbols, function) in [
        ("C", ["Ebdim7", "Gaug/Db", "C7"], "subV/I"),
        ("F", ["Am7b5", "Daug/Ab", "G7"], "subV/II"),
        ("G", ["E7", "Eaug/Bb", "A7"], "subV/II"),
    ] {
        let progression: Vec<_> = symbols.iter().map(|s| item(s)).collect();
        let display = Romanizer::new(tonic)
            .unwrap()
            .display_progression(&progression);
        assert_eq!(
            display[1].function_label.as_deref(),
            Some(function),
            "{symbols:?}"
        );
    }
}

#[test]
fn blackadder_target_heard_as_sus_has_no_minor_mode() {
    // Am7/D is D9sus4, the V: subV/V, not the subV/v of its upper minor chord.
    for (tonic, symbols, function) in [
        ("G", ["Em7", "Aaug/Eb", "Am7/D"], "subV/V"),
        ("A", ["C#m7", "F#aug/C", "F#m7/B"], "subV/II"),
        ("G", ["Em7", "Baug/F", "Em7"], "subV/vi"),
    ] {
        let progression: Vec<_> = symbols.iter().map(|s| item(s)).collect();
        let display = Romanizer::new(tonic)
            .unwrap()
            .display_progression(&progression);
        assert_eq!(
            display[1].function_label.as_deref(),
            Some(function),
            "{symbols:?}"
        );
    }
}

#[test]
fn blackadder_label_names_its_bass_as_the_symbol_does() {
    // Eaug/Bb in C was written with Bb and read #VI7(9,b5).
    let progression: Vec<_> = ["Am7", "Eaug/Bb", "Dm7"].iter().map(|s| item(s)).collect();
    let display = Romanizer::new("C")
        .unwrap()
        .display_progression(&progression);
    assert_eq!(display[1].theoretical_symbol, "Eaug/Bb");
    assert_eq!(display[1].global_label, "bVII7(9,#11)");
}

#[test]
fn blackadder_before_the_supertonic_is_the_dominant_of_five() {
    // Caug/F# Dm7 in C, D7(9,#11)/F# with the ii before its V, was SDm.
    for (tonic, symbols, label) in [
        ("C", ["Am7", "Caug/F#", "Dm7", "G7"], "II7(9,#11)/#IV"),
        ("E", ["E", "Eaug/A#", "F#m7(9)", "B7"], "II7(9,#11)/#IV"),
        ("F", ["F", "Faug/B", "Gm7", "C7"], "II7(9,#11)/#IV"),
    ] {
        let progression: Vec<_> = symbols.iter().map(|s| item(s)).collect();
        let display = Romanizer::new(tonic)
            .unwrap()
            .display_progression(&progression);
        assert_eq!(display[1].theoretical_symbol, symbols[1]);
        assert_eq!(display[1].global_label, label, "{symbols:?}");
        assert_eq!(
            display[1].function_label.as_deref(),
            Some("V/V"),
            "{symbols:?}"
        );
    }
}

#[test]
fn blackadder_on_the_leading_tone_is_the_half_diminished_two_of_the_relative_minor() {
    // CM7 Caug/F# Fdim7 Em7 in G was Caug/Gb, IVaug/bI, the bass named
    // as a subV of the passing chord.
    let romanizer = Romanizer::new("G").unwrap();
    for symbols in [
        vec!["Bm7", "CM7", "Caug/F#", "Fdim7", "Em7(9,11)"],
        vec!["Bm7", "CM7", "Caug/F#", "Em7"],
    ] {
        let progression: Vec<_> = symbols.iter().map(|s| item(s)).collect();
        let display = romanizer.display_progression(&progression);
        assert_eq!(display[2].theoretical_symbol, "Caug/F#");
        assert_eq!(display[2].global_label, "VIIm7-5(9)");
        assert_eq!(display[2].function_label.as_deref(), Some("PD"));

        // the V of the key, its notes the same, comes next
        let paths = romanizer.analyze_top_k_interpretations(&progression, 8);
        let structures: Vec<_> = paths
            .iter()
            .filter_map(|path| path.selections[2].blackadder.as_ref())
            .map(|reading| reading.structure)
            .collect();
        assert_eq!(
            structures[0],
            BlackadderStructure::HalfDiminishedAddNineOmitThird
        );
        let dominant = structures
            .iter()
            .position(|structure| *structure == BlackadderStructure::RootlessDominantThirdInBass);
        assert!(
            dominant.is_some_and(|position| position > 0),
            "{structures:?}"
        );
    }

    // Caug/Gb stays the subV of F
    let progression: Vec<_> = ["GM7", "Caug/F#", "FM7"].iter().map(|s| item(s)).collect();
    assert_eq!(
        romanizer.display_progression(&progression)[1].theoretical_symbol,
        "Caug/Gb"
    );
}

#[test]
fn a_related_ii_is_named_a_fourth_below_its_dominant_as_named() {
    // G#m7 C#7 Gm7/C in D was Abm7 C#7, the ii named from Db7 (the subV of
    // C) while the subV kept its name on the scale: an augmented third.
    for (key, symbols, wanted) in [
        ("D", vec!["D6", "G#m7", "C#7", "Gm7/C"], ["G#m7", "C#7"]),
        ("F", vec!["FM7", "Bm7", "E7", "Eb"], ["Bm7", "E7"]),
        ("C", vec!["C", "Abm7", "Db7", "C"], ["Abm7", "Db7"]),
    ] {
        let romanizer = Romanizer::new(key).unwrap();
        let progression: Vec<_> = symbols.iter().map(|s| item(s)).collect();
        let display = romanizer.display_progression(&progression);
        assert_eq!(
            [
                display[1].theoretical_symbol.as_str(),
                display[2].theoretical_symbol.as_str()
            ],
            wanted,
            "{symbols:?} in {key}"
        );
    }
}

#[test]
fn a_diminished_chord_is_named_from_the_note_it_leads_to() {
    // C Em/B A#dim7 F#7 B in E minor was Bbdim7, as if on bIII of G; G#dim7
    // E7 in C was Abdim7, and C#dim7 A7 was Dbdim7.
    for (key, symbols, index, wanted) in [
        ("G", vec!["C", "Em/B", "Bbdim7", "F#7", "B"], 2, "A#dim7"),
        ("G", vec!["Em/G", "Bbdim7/E", "F#7", "B7"], 1, "A#dim7/E"),
        ("G", vec!["F/A", "Bbdim7", "Em/B", "B7", "Em"], 1, "A#dim7"),
        ("C", vec!["Am", "Abdim7", "E7", "Am"], 1, "G#dim7"),
        ("C", vec!["C", "Dbdim7", "A7", "Dm"], 1, "C#dim7"),
        ("C", vec!["C", "Dbdim7", "G7/D", "C"], 1, "C#dim7"),
        (
            "D",
            vec!["Bm", "Bbdim7/G", "Em", "C#m7-5", "F#7"],
            1,
            "A#dim7/G",
        ),
        ("C", vec!["G", "Abdim", "FM7"], 1, "G#dim"),
        // falling, it is still a flat
        ("C", vec!["Am", "G#dim7", "C/G"], 1, "Abdim7"),
        ("C", vec!["FM7", "G#dim7", "Em7"], 1, "Abdim7"),
        ("C", vec!["Em7", "D#dim7", "Dm7"], 1, "Ebdim7"),
        ("C", vec!["C/E", "D#dim7", "G7/D"], 1, "Ebdim7"),
        ("C", vec!["Am", "G#dim7", "G7", "C"], 1, "Abdim7"),
    ] {
        let romanizer = Romanizer::new(key).unwrap();
        let progression: Vec<_> = symbols.iter().map(|s| item(s)).collect();
        assert_eq!(
            romanizer.display_progression(&progression)[index].theoretical_symbol,
            wanted,
            "{symbols:?} in {key}"
        );
    }
}

/// The display of one chord of a progression: its theoretical symbol, its
/// degree and its function.
fn shown(key: &str, symbols: &[&str], index: usize) -> (String, String, Option<String>) {
    let progression: Vec<_> = symbols.iter().map(|s| item(s)).collect();
    let display = Romanizer::new(key)
        .unwrap()
        .display_progression(&progression);
    let chord = display
        .into_iter()
        .find(|chord| chord.event_index == index)
        .unwrap();
    (
        chord.theoretical_symbol,
        chord.global_label,
        chord.function_label,
    )
}

#[test]
fn a_blackadder_subv_is_named_on_the_letter_above_its_target() {
    // Faug/B Bb in Bb was #I7(9,b5): a flat preference has no flat name for
    // B.  The root of a subV is the bII of its target, on the next letter.
    for (key, symbols, symbol, degree, function) in [
        (
            "Bb",
            vec!["Cm7", "Faug/B", "Bb"],
            "Faug/Cb",
            "bII7(9,#11)",
            "subV/I",
        ),
        (
            "C",
            vec!["Dm7", "Gaug/C#", "C"],
            "Gaug/Db",
            "bII7(9,#11)",
            "subV/I",
        ),
        (
            "F",
            vec!["Gm7", "Caug/F#", "F"],
            "Caug/Gb",
            "bII7(9,#11)",
            "subV/I",
        ),
        (
            "Db",
            vec!["Ebm7", "Abaug/D", "Db"],
            "Abaug/Ebb",
            "bII7(9,#11)",
            "subV/I",
        ),
        (
            "C",
            vec!["Em7-5", "Caug/A#", "Am7"],
            "Eaug/Bb",
            "bVII7(9,#11)",
            "subV/vi",
        ),
        (
            "Ab",
            vec!["Cm7", "Faug/B", "Bbm7"],
            "Faug/Cb",
            "bIII7(9,#11)",
            "subV/ii",
        ),
        (
            "G",
            vec!["Em7", "Gaug/C#", "C"],
            "Gaug/Db",
            "bV7(9,#11)",
            "subV/IV",
        ),
        // of a dominant too
        (
            "C",
            vec!["Dm7", "Gaug/C#", "C7", "FM7"],
            "Gaug/Db",
            "bII7(9,#11)",
            "subV/I",
        ),
    ] {
        let (theoretical, global, functional) = shown(key, &symbols, 1);
        assert_eq!(
            (theoretical.as_str(), global.as_str(), functional.as_deref()),
            (symbol, degree, Some(function)),
            "{symbols:?} in {key}"
        );
    }
}

#[test]
fn an_approach_bass_under_v_plus_falls_on_the_flat_fifth() {
    // I Iaug/bV IV: the bass passes down 5 b5 4.
    for (key, symbols, symbol, degree) in [
        ("C", vec!["C", "Caug/F#", "FM7"], "Caug/Gb", "Iaug/bV"),
        ("G", vec!["G", "Gaug/C#", "CM7"], "Gaug/Db", "Iaug/bV"),
        ("F", vec!["F/C", "Faug/B", "BbM7"], "Faug/Cb", "Iaug/bV"),
        ("E", vec!["E", "Eaug/A#", "AM7"], "Eaug/Bb", "Iaug/bV"),
    ] {
        let (theoretical, global, functional) = shown(key, &symbols, 1);
        assert_eq!(
            (theoretical.as_str(), global.as_str(), functional.as_deref()),
            (symbol, degree, Some("V+/IV")),
            "{symbols:?} in {key}"
        );
    }
}

#[test]
fn a_blackadder_bass_keeps_the_name_its_own_chord_gives_it() {
    // F# is the third of D7 and the root of F#m7-5: those readings keep it
    // sharp, beside the Gb of a subV or of a bass passing down to F.
    for (key, symbols, symbol, degree, function) in [
        (
            "C",
            vec!["C", "Caug/Gb", "G7"],
            "Caug/F#",
            "II7(9,#11)/#IV",
            "V/V",
        ),
        (
            "C",
            vec!["Am7", "Caug/Gb", "Dm7", "G7"],
            "Caug/F#",
            "II7(9,#11)/#IV",
            "V/V",
        ),
        (
            "C",
            vec!["Am7", "Caug/Gb", "B7"],
            "Caug/F#",
            "#IVm7-5(9)",
            "PD",
        ),
        (
            "G",
            vec!["CM7", "Caug/Gb", "Em7"],
            "Caug/F#",
            "VIIm7-5(9)",
            "PD",
        ),
        // the third of V/V in B is E#, where a sharp preference wrote F (bV)
        (
            "B",
            vec!["B", "Baug/F", "F#7"],
            "Baug/E#",
            "II7(9,#11)/#IV",
            "V/V",
        ),
        // the root of a iiø a fifth over its V: B under E7, not Cb
        (
            "A",
            vec!["Fm7", "Faug/B", "E7"],
            "Faug/B",
            "IIm7-5(9)",
            "PD",
        ),
    ] {
        let (theoretical, global, functional) = shown(key, &symbols, 1);
        assert_eq!(
            (theoretical.as_str(), global.as_str(), functional.as_deref()),
            (symbol, degree, Some(function)),
            "{symbols:?} in {key}"
        );
    }

    // where the bass passes down to F, the same notes read as F#m7-5(9) or
    // as the subV of F keep their own names among the candidates
    let progression = [item("C"), item("Caug/F#"), item("FM7")];
    let result = Romanizer::new("C")
        .unwrap()
        .annotate_progression(&progression);
    let alters: Vec<_> = result[1]
        .hybrid_candidates
        .iter()
        .filter_map(|candidate| candidate.analysis.alter.as_deref())
        .collect();
    assert!(alters.contains(&"F#m7-5(9)"), "{alters:?}");
    assert!(alters.contains(&"Gb7(9,#11)"), "{alters:?}");
    assert!(!alters.contains(&"Gbm7-5(9)"), "{alters:?}");
    // and the dominant over its third, though nothing here resolves it
    assert!(alters.contains(&"D7(9,#11)/F#"), "{alters:?}");
    let (_, global, _) = shown("C", &["C", "Caug/F#", "FM7"], 1);
    assert_eq!(global, "Iaug/bV");
}

#[test]
fn a_blackadder_is_subdominant_minor_on_flat_seven_or_where_sdm_goes() {
    // bVII7(9,#11), IVmM7 over bVII, from IV to iii: IV IVm iii
    for (key, symbols) in [
        ("C", vec!["FM7", "Eaug/Bb", "Em7"]),
        ("D", vec!["GM7", "F#aug/C", "F#m7"]),
        ("C", vec!["Fm", "Eaug/Bb", "Dm7/G"]),
        // named by the key, from which it is borrowed, not by a bass rising
        // a semitone to the next (A# to B): bVII, not #VI7(9,b5)
        ("C", vec!["C", "Eaug/A#", "Faug/B", "C"]),
        ("F", vec!["Em7-5", "Aaug/Eb", "Eaug/Gb", "F"]),
    ] {
        let (_, global, function) = shown(key, &symbols, 1);
        assert_eq!(
            (global.as_str(), function.as_deref()),
            ("bVII7(9,#11)", Some("SDm")),
            "{symbols:?} in {key}"
        );
    }

    // holding the flat sixth is not enough: from II or #IV to a chord SDm
    // does not go to, it was SDm, and is left without a function.  A
    // Blackadder on I is not the tonic chord.
    for (key, symbols) in [
        ("C", vec!["C", "Abaug/D", "Am7"]),
        ("C", vec!["C", "Abaug/D", "Daug/C"]),
        ("C", vec!["Am7", "Caug/F#", "Bm7-5"]),
        ("G", vec!["G", "Gaug/C#", "Am7"]),
    ] {
        let (_, _, function) = shown(key, &symbols, 1);
        assert_ne!(function.as_deref(), Some("SDm"), "{symbols:?} in {key}");
    }
}

#[test]
fn a_blackadder_held_into_a_chord_of_its_root_is_that_chord() {
    // II7(9,#11) IIm7 V7 I: the dominant goes to the minor chord of its own
    // root, the ii of the V it leads to, as the V/V over its third does.
    for (key, symbols, degree, function) in [
        (
            "A",
            vec!["D", "Aaug/B", "Bm7", "E7", "A"],
            "II7(9,#11)",
            "V/V",
        ),
        (
            "F",
            vec!["F", "C#aug/G", "Gm7", "C7", "F"],
            "II7(9,#11)",
            "V/V",
        ),
        (
            "C",
            vec!["Am7", "C#aug/G", "Gm7", "C7", "FM7"],
            "V7(9,#11)",
            "V/I",
        ),
    ] {
        let (_, global, functional) = shown(key, &symbols, 1);
        assert_eq!(
            (global.as_str(), functional.as_deref()),
            (degree, Some(function)),
            "{symbols:?} in {key}"
        );
    }

    // into the plain chord of its root: its tensions resolve
    for (key, symbols, degree) in [
        // the #11 of the dominant to its fifth
        ("C", vec!["C", "G#aug/D", "D7", "G"], "II7(9,#11)"),
        ("C", vec!["Dm7", "C#aug/G", "G7", "C"], "V7(9,#11)"),
        // the ninth of the half-diminished chord up to its minor third
        (
            "C",
            vec!["C", "Caug/F#", "F#m7-5", "B7", "Em"],
            "#IVm7-5(9)",
        ),
        (
            "Bb",
            vec!["Bb", "Bbaug/E", "Em7-5", "A7", "Dm"],
            "#IVm7-5(9)",
        ),
    ] {
        let (_, global, _) = shown(key, &symbols, 1);
        assert_eq!(global, degree, "{symbols:?} in {key}");
    }
}

#[test]
fn blackadders_a_whole_tone_apart_move_in_one_whole_tone_collection() {
    // Each is in the collection of the one beside it and the line moves
    // inside that collection: the succession is the whole-tone context.  The
    // last one still resolves as it would alone.
    for (key, symbols, expected) in [
        (
            "C",
            vec!["Daug/C", "Caug/Bb", "Bbaug/Ab", "G7", "C"],
            vec![
                ("I7(9,#11)", "WT"),
                ("bVII7(9,#11)", "WT"),
                ("bVI7(9,#11)", "subV/V"),
            ],
        ),
        (
            "G",
            vec!["Caug/Bb", "Daug/C", "Eaug/D", "G"],
            vec![
                ("bIII7(9,#11)", "WT"),
                ("IV7(9,#11)", "WT"),
                ("V7(9,#11)", "V/I"),
            ],
        ),
        (
            "D",
            vec!["Gaug/F", "Faug/Eb", "D"],
            vec![("bIII7(9,#11)", "WT"), ("bII7(9,#11)", "subV/I")],
        ),
        (
            "A",
            vec!["Eaug/D", "Daug/C", "A"],
            vec![("IV7(9,#11)", "WT"), ("bIII7(9,#11)", "WT")],
        ),
        (
            "C",
            vec!["Caug/Bb", "Daug/C", "G7", "C"],
            vec![("bVII7(9,#11)", "WT"), ("IIaug7/I", "V+/V")],
        ),
    ] {
        for (index, (degree, function)) in expected.into_iter().enumerate() {
            let (_, global, functional) = shown(key, &symbols, index);
            assert_eq!(
                (global.as_str(), functional.as_deref()),
                (degree, Some(function)),
                "{symbols:?} in {key}, chord {index}"
            );
        }
    }

    // A Blackadder alone, a semitone from the next, or beside an augmented
    // chord that is not a Blackadder has no whole-tone motion written
    for (key, symbols) in [
        ("C", vec!["Daug/C", "C"]),
        ("C", vec!["Daug/C", "C#aug/B", "C"]),
        ("C", vec!["Daug/C", "Caug", "Bb"]),
        ("C", vec!["Eaug/D", "Gaug/F#"]),
        // Eb/F holds the same whole step, but it is a sus chord, not an aug
        ("C", vec!["Daug/C", "Eb/F", "Bb"]),
    ] {
        let (_, _, functional) = shown(key, &symbols, 0);
        assert_ne!(functional.as_deref(), Some("WT"), "{symbols:?} in {key}");
    }
}

#[test]
fn a_blackadder_a_semitone_over_the_next_is_its_subv() {
    // the next is a dominant on its bass, and a subV goes to a dominant as
    // it does to a tonic (Db7 G7): Ab7(9,#11) G7(9,#11) C
    for (key, symbols, expected) in [
        (
            "C",
            vec!["Bbaug/Ab", "Aaug/G", "C"],
            vec![("bVI7(9,#11)", "subV/V"), ("V7(9,#11)", "V/I")],
        ),
        // named on the letter above the bass it falls to, as any subV is
        (
            "Db",
            vec!["Bbm7", "Ebaug/A", "Daug/Ab", "Db"],
            vec![("vi7", ""), ("bVI7(9,#11)", "subV/V"), ("V7(9,#11)", "V/I")],
        ),
        (
            "C",
            vec!["Eaug/D", "Ebaug/Db", "C"],
            vec![("bbIII7(9,#11)", "subV/bII"), ("bII7(9,#11)", "subV/I")],
        ),
    ] {
        for (index, (degree, function)) in expected.into_iter().enumerate() {
            if function.is_empty() {
                continue;
            }
            let (_, global, functional) = shown(key, &symbols, index);
            assert_eq!(
                (global.as_str(), functional.as_deref()),
                (degree, Some(function)),
                "{symbols:?} in {key}, chord {index}"
            );
        }
    }
}

#[test]
fn blackadders_a_fourth_apart_are_a_chain_of_dominants() {
    // Each is the dominant of the next one's bass: D7(9,#11) G7(9,#11) C.
    // Alone the first of them was SDm (D F# G# C holds Ab) or had no
    // function, because the root of the next was its upper augmented triad.
    for (key, symbols, expected) in [
        (
            "C",
            vec!["Eaug/D", "Aaug/G", "C"],
            vec![("II7(9,#11)", "V/V"), ("V7(9,#11)", "V/I")],
        ),
        (
            "C",
            vec!["Baug/A", "Eaug/D", "Aaug/G", "C"],
            vec![
                ("VI7(9,#11)", "V/II"),
                ("II7(9,#11)", "V/V"),
                ("V7(9,#11)", "V/I"),
            ],
        ),
        (
            "F",
            vec!["Eaug/D", "Aaug/G", "Daug/C", "F"],
            vec![
                ("VI7(9,#11)", "V/II"),
                ("II7(9,#11)", "V/V"),
                ("V7(9,#11)", "V/I"),
            ],
        ),
        (
            "Bb",
            vec!["F#aug/E", "Baug/A", "Eaug/D", "Aaug/G", "Cm7", "F7", "Bb"],
            vec![
                ("#IV7(9,#11)", "V/VII"),
                ("VII7(9,#11)", "V/III"),
                ("III7(9,#11)", "V/VI"),
                ("VI7(9,#11)", "V/ii"),
            ],
        ),
        (
            "G",
            vec!["Daug/C", "Gaug/F", "Caug/Bb", "Eb"],
            vec![
                ("IV7(9,#11)", "V/bVII"),
                ("bVII7(9,#11)", "V/bIII"),
                ("bIII7(9,#11)", "V/bVI"),
            ],
        ),
        // a target is named a fourth above its dominant, Ab7 to Db, though
        // it is written over C#
        (
            "C",
            vec!["Daug/Ab", "Gaug/C#", "C"],
            vec![("bVI7(9,#11)", "V/bII"), ("bII7(9,#11)", "subV/I")],
        ),
        // the last link is the augmented dominant of the tonic: C7 G+7/F C
        (
            "C",
            vec!["Daug/C", "Gaug/F", "C"],
            vec![("I7(9,#11)", "V/IV"), ("Vaug7/IV", "V+/I")],
        ),
    ] {
        for (index, (degree, function)) in expected.into_iter().enumerate() {
            let (_, global, functional) = shown(key, &symbols, index);
            assert_eq!(
                (global.as_str(), functional.as_deref()),
                (degree, Some(function)),
                "{symbols:?} in {key}, chord {index}"
            );
        }
    }
}

#[test]
fn only_the_augmented_triad_alone_is_read_from_its_notes_over_the_bass() {
    // Caug7/D has a Bb, Caug(addb9)/D a Db, Caug(no3)/D no E: not the four
    // notes of a Blackadder, nor an mM7 or augM7 over A or B
    for symbol in [
        "Caug7/D",
        "Caug(addb9)/D",
        "Caug(add#9)/D",
        "Caug(no3)/D",
        "Caug7/A",
        "Caug(addb9)/A",
        "Caug7/B",
        "Caug(no3)/B",
    ] {
        let (theoretical, global, functional) = shown("C", &["C", symbol, "FM7"], 1);
        assert_eq!(theoretical, symbol);
        assert!(
            !global.contains("7(9,") && !global.contains("mM7") && !global.contains("augM7"),
            "{symbol}: {global}"
        );
        assert_eq!(functional, None, "{symbol}");
    }
    // the triad alone still is
    assert_eq!(shown("C", &["C", "Caug/D", "FM7"], 1).0, "G#aug/D");
    assert_eq!(shown("C", &["Am", "Caug/A", "Am7"], 1).1, "VImM7");
}

#[test]
fn an_augmented_seventh_is_a_dominant_with_its_minor_seventh() {
    // Gaug7 is G B D# F: the V+7 of C, not the GaugM7 its bare 7 was read as
    for (key, symbols, degree, function) in [
        ("C", vec!["Dm7", "Gaug7", "C"], "Vaug7", "D"),
        ("C", vec!["Dm7", "G+7", "C"], "V+7", "D"),
        ("C", vec!["Dm7", "Gaug7(9)", "C"], "Vaug7(9)", "D"),
        ("C", vec!["C", "Caug7", "F"], "Iaug7", "V/IV"),
        ("C", vec!["C", "Caug7/Bb", "F"], "Iaug7", "V/IV"),
    ] {
        let (_, global, functional) = shown(key, &symbols, 1);
        assert_eq!(
            (global.as_str(), functional.as_deref()),
            (degree, Some(function)),
            "{symbols:?} in {key}"
        );
    }
    // an augmented chord over a tritone is not a sus chord: DaugM7/G# is
    // G# A# C# D F#, its D a flat fifth beside the fourth
    let (_, global, _) = shown("E", &["DM7", "DaugM7/G#", "DM7/A"], 1);
    assert!(!global.contains("sus"), "{global}");
}
