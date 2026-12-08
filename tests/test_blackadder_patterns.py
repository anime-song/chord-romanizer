"""Regression tests built from small, synthetic harmonic patterns."""

import pytest

from chord_romanizer import Romanizer


@pytest.mark.parametrize(
    ("tonic", "progression", "axis", "expected"),
    [
        ("B", ["Daug/C", "B"], "function", "tritone_substitute"),
        ("C", ["Abaug/Bb", "C"], "function", "subdominant_minor"),
        (
            "G",
            ["G#aug/F#", "GM7/D"],
            "structure",
            "rootless_dominant_third_in_bass",
        ),
        (
            "C",
            ["Caug/F#", "B7"],
            "structure",
            "half_diminished_add_nine_omit_third",
        ),
    ],
)
def test_semantic_top_five_contains_abstract_functional_reading(
    tonic, progression, axis, expected
):
    paths = Romanizer.strict(tonic).analyze_top_k_interpretations(
        progression, k=5
    )

    assert any(
        selection.event_index == 0
        and selection.blackadder is not None
        and getattr(selection.blackadder, axis) == expected
        for path in paths
        for selection in path.selections
    )


def test_text_only_analysis_retains_observation_dependent_readings():
    result = Romanizer.strict("C").annotate_progression(["Daug/C"])[0]
    readings = [
        interpretation["blackadder"]
        for interpretation in result.functional_interpretations
        if interpretation["blackadder"] is not None
    ]

    assert any(reading["structure"] == "whole_tone_subset" for reading in readings)
    assert any(reading["origin"] == "split_voice_leading" for reading in readings)
    assert any(reading["origin"] == "incidental" for reading in readings)


def test_half_diminished_reading_requires_root_related_dominant_for_top_label():
    romanizer = Romanizer.strict("C")

    f_sharp_to_b = romanizer.display_progression(["Caug/F#", "B7"])
    b_to_e = romanizer.display_progression(["Faug/B", "E7"])
    unrelated = romanizer.display_progression(["Caug/F#", "G7"])
    isolated = romanizer.display_progression(["Caug/F#"])

    assert f_sharp_to_b[0].combined_label == "Caug/F# [#IVm7-5(9)|PD]"
    assert b_to_e[0].combined_label == "Faug/B [VIIm7-5(9)|PD]"
    assert unrelated[0].combined_label == "Caug/F# [II7(9,#11)/#IV|V/V]"
    assert "m7-5(9)" not in isolated[0].combined_label


def test_augmented_dominant_with_approach_bass_outranks_substitute():
    romanizer = Romanizer.strict("C")
    progression = ["C", "Caug/F#", "FM7"]
    display = romanizer.display_progression(progression)
    paths = romanizer.analyze_top_k_interpretations(progression, k=3)
    reading = paths[0].selections[1].blackadder

    # the bass passes down 5 b5 4
    assert display[1].combined_label == "Caug/Gb [Iaug/bV|V+/IV]"
    assert reading is not None
    assert reading.structure == "augmented_triad_over_bass"
    assert reading.function == "secondary_dominant"
    assert reading.origin == "upper_structure_with_independent_bass"
    assert reading.canonical_bass == "Gb"
    assert reading.effective_root == "C"
    assert reading.target_root == "F"
    assert "chromatic_approach_bass" in reading.classification.families
    assert any(
        evidence.rule_id
        == "builtin.blackadder.transition.augmented_dominant_approach_bass"
        for evidence in paths[0].evidence
    )

def test_unresolved_fallback_families_reach_semantic_top_five():
    paths = Romanizer.strict("C").analyze_top_k_interpretations(
        ["Bbaug/C"], k=5
    )
    readings = [
        selection.blackadder
        for path in paths
        for selection in path.selections
        if selection.event_index == 0 and selection.blackadder is not None
    ]

    assert any(reading.structure == "whole_tone_subset" for reading in readings)
    assert any(reading.origin == "split_voice_leading" for reading in readings)
    assert any(reading.origin == "incidental" for reading in readings)


@pytest.mark.parametrize(
    ("tonic", "progression", "expected"),
    [
        # a whole step apart: within one whole-tone collection
        (
            "C",
            ["Daug/C", "Caug/Bb", "Bbaug/Ab", "G7", "C"],
            ["WT", "WT", "subV/V"],
        ),
        # a fourth apart: a chain of dominants
        ("C", ["Baug/A", "Eaug/D", "Aaug/G", "C"], ["V/II", "V/V", "V/I"]),
    ],
)
def test_blackadder_successions(tonic, progression, expected):
    display = Romanizer.strict(tonic).display_progression(progression)

    assert [chord.function_label for chord in display[: len(expected)]] == expected


@pytest.mark.parametrize(
    ("tonic", "progression", "index", "symbol", "degree"),
    [
        # An augmented triad a minor third over the bass is the bass's mM7
        # (the line cliche), one a semitone over it an augM7 over its seventh.
        ("C", ["Am", "Caug/A", "Am7", "Am6"], 1, "Caug/A", "VImM7"),
        ("C", ["Am", "Eaug/A", "Am7"], 1, "Caug/A", "VImM7"),
        ("F", ["Fm", "G#aug/F", "Fm7"], 1, "Abaug/F", "ImM7"),
        ("C", ["C", "Caug/B", "Am"], 1, "Caug/B", "IaugM7/VII"),
        ("C", ["C", "G#aug/B", "Am"], 1, "Caug/B", "IaugM7/VII"),
        # its bass named from where it moves: Eb falls to D
        ("D", ["Gm7", "Bbaug/D#", "D"], 1, "Gbaug/Eb", "bIImM7"),
    ],
)
def test_augmented_triads_over_a_bass_are_named_as_the_chords_they_make(
    tonic, progression, index, symbol, degree
):
    shown = Romanizer.strict(tonic).display_progression(progression)[index]

    assert shown.theoretical_symbol == symbol
    assert shown.global_label == degree
